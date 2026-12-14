//! Real-world `gh-wait` acceptance fixture against the committed
//! `examples/gh-wait/rust/cli.rs` bindings and real pinned `parley-vous` `e540b32`.
//!
//! Proves:
//! - Generated `checks` and `review` parsing, defaults (`--timeout 1800`),
//!   explicit overrides, `--by` rejection on `checks` (`cli.unknown_option`),
//!   and missing `--by` rejection on `review` (`cli.missing_required`).
//! - Application-level domain validation cleanly OUTSIDE the generated parser
//!   (GitHub PR URL, 40-hex commit SHA normalized to lowercase, GitHub login
//!   syntax normalized to lowercase, timeout range `1..=86400`), triggering
//!   `parley-vous.startup.failed` (exit 3) with zero receipts written.
//! - Native Parley-vous integration (`reads`, `writes`, `secrets`,
//!   `retention: Some(100)`, `network: true`, `idempotent: false`, `--schema`
//!   and `--help` discovery, `--human`/`--humanize` rendering,
//!   `gh-wait.snapshot@1.0.0` Draft 2020-12 wire-envelope schema validation,
//!   and zero-defect `parley_vous::read::read_receipt_file` verification).
#![forbid(unsafe_code)]

use native_binding_test::gh_wait;
use parley_vous::bridge::{
    DeclaredType, EmitRequest, HookAction, HookContract, HookReply, HumanRenderer, RECORD_WRITTEN,
    RUN_DISCOVERED, Route, ToolDeclaration,
};
use parley_vous::messages::{SchemaRef, StartupFailed};
use parley_vous::port::{Clock, StreamName, Streams};
use parley_vous::read::{FileRead, ReadOptions, read_receipt_file};
use parley_vous::{Adapter, NativeEnvironment, NativeFilesystem};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const CASE_ENV: &str = "WESLEY_GH_WAIT_ACCEPTANCE_CASE";
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

const SAMPLE_URL: &str = "https://github.com/flyingrobots/wesley-cli/pull/45";
const SAMPLE_SHA_UPPER: &str = "DEADBEEF0123456789ABCDEF0123456789ABCDEF";
const SAMPLE_SHA_LOWER: &str = "deadbeef0123456789abcdef0123456789abcdef";

// ---------------------------------------------------------------------------
// Application-level domain validation (cleanly OUTSIDE the generated parser)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct ValidatedPrUrl {
    owner: String,
    repo: String,
    number: i32,
}

impl ValidatedPrUrl {
    fn pr_ref(&self) -> String {
        format!("{}/{}#{}", self.owner, self.repo, self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ValidatedGhWaitArgs {
    Checks {
        pr: ValidatedPrUrl,
        head: String,
        timeout: i32,
    },
    Review {
        pr: ValidatedPrUrl,
        head: String,
        by: String,
        timeout: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DomainValidationError {
    field: &'static str,
    problem: String,
}

fn validate_pr_url(raw: &str) -> Result<ValidatedPrUrl, DomainValidationError> {
    let rest = raw
        .strip_prefix("https://github.com/")
        .ok_or_else(|| DomainValidationError {
            field: "url",
            problem: format!(
                "invalid GitHub PR URL `{raw}`: expected https://github.com/<owner>/<repo>/pull/<number>"
            ),
        })?;
    let segments: Vec<&str> = rest.split('/').collect();
    if segments.len() != 4 || segments[2] != "pull" {
        return Err(DomainValidationError {
            field: "url",
            problem: format!(
                "invalid GitHub PR URL `{raw}`: expected https://github.com/<owner>/<repo>/pull/<number>"
            ),
        });
    }
    let owner = segments[0];
    let repo = segments[1];
    let num_str = segments[3];
    if owner.is_empty()
        || !owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || owner.starts_with('-')
        || owner.ends_with('-')
    {
        return Err(DomainValidationError {
            field: "url",
            problem: format!("invalid GitHub owner `{owner}` in PR URL `{raw}`"),
        });
    }
    if repo.is_empty()
        || !repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err(DomainValidationError {
            field: "url",
            problem: format!("invalid GitHub repository `{repo}` in PR URL `{raw}`"),
        });
    }
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(DomainValidationError {
            field: "url",
            problem: format!("invalid PR number `{num_str}` in PR URL `{raw}`"),
        });
    }
    let number: i32 = num_str.parse().map_err(|_| DomainValidationError {
        field: "url",
        problem: format!("PR number `{num_str}` out of 1..=i32::MAX range"),
    })?;
    if number < 1 {
        return Err(DomainValidationError {
            field: "url",
            problem: format!("PR number `{num_str}` must be >= 1"),
        });
    }
    Ok(ValidatedPrUrl {
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        number,
    })
}

fn validate_commit_sha(raw: &str) -> Result<String, DomainValidationError> {
    if raw.len() != 40 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(DomainValidationError {
            field: "head",
            problem: format!("invalid commit SHA `{raw}`: expected a full 40-hex commit SHA"),
        });
    }
    Ok(raw.to_ascii_lowercase())
}

fn validate_github_login(raw: &str) -> Result<String, DomainValidationError> {
    let lower = raw.to_ascii_lowercase();
    let stem = lower.strip_suffix("[bot]").unwrap_or(&lower);
    let bytes = stem.as_bytes();
    let valid_first = bytes
        .first()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let valid_rest = bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-');
    if !valid_first || !valid_rest {
        return Err(DomainValidationError {
            field: "by",
            problem: format!("invalid GitHub login `{raw}`: expected [a-z0-9][a-z0-9-]*(?:[bot])?"),
        });
    }
    Ok(lower)
}

fn validate_timeout(timeout: i32) -> Result<i32, DomainValidationError> {
    if !(1..=86_400).contains(&timeout) {
        return Err(DomainValidationError {
            field: "timeout",
            problem: format!("invalid timeout `{timeout}`: must be within 1..=86400 seconds"),
        });
    }
    Ok(timeout)
}

fn validate_gh_wait_args(
    args: &gh_wait::CliArgs,
) -> Result<ValidatedGhWaitArgs, DomainValidationError> {
    match args {
        gh_wait::CliArgs::Checks(checks) => Ok(ValidatedGhWaitArgs::Checks {
            pr: validate_pr_url(&checks.url)?,
            head: validate_commit_sha(&checks.head)?,
            timeout: validate_timeout(checks.timeout)?,
        }),
        gh_wait::CliArgs::Review(review) => Ok(ValidatedGhWaitArgs::Review {
            pr: validate_pr_url(&review.url)?,
            head: validate_commit_sha(&review.head)?,
            by: validate_github_login(&review.by)?,
            timeout: validate_timeout(review.timeout)?,
        }),
    }
}

fn emit_domain_startup_failure(
    adapter: &mut Adapter,
    err: &DomainValidationError,
    human: bool,
) -> (StartupFailed, u8) {
    let (_, host) = adapter.wire();
    let failure = StartupFailed {
        event: "startup.failed".to_owned(),
        t: Clock::wall(host.clock).get(),
        seq: 0,
        run: "00000000000000000000000000".to_owned(),
        tool: gh_wait::TOOL.to_owned(),
        v: gh_wait::VERSION.to_owned(),
        code: "startup.arguments_invalid".to_owned(),
        problem: err.problem.clone(),
        remedy: Some(format!(
            "Supply a valid value for `{}` and retry.",
            err.field
        )),
        remedy_target: None,
        schema: SchemaRef {
            id: StartupFailed::SCHEMA_ID.to_owned(),
            version: StartupFailed::SCHEMA_VERSION.to_owned(),
        },
        extra: serde_json::Map::new(),
    };
    let line = if human {
        format!("{}: {}\n", failure.code, failure.problem)
    } else {
        let mut json = serde_json::to_string(&failure).expect("serialize startup.failed");
        json.push('\n');
        json
    };
    let status = if Streams::write(host.streams, StreamName::Stderr, line.as_bytes()).is_err() {
        4
    } else {
        3
    };
    (failure, status)
}

// ---------------------------------------------------------------------------
// Tool declaration & helpers
// ---------------------------------------------------------------------------

fn gh_wait_tool_declaration() -> ToolDeclaration {
    let core_error = DeclaredType {
        id: "parley-vous.error".to_owned(),
        version: "1.0.0".to_owned(),
        schema: None,
    };
    gh_wait::tool_declaration(
        Some(100),
        |_cmd| gh_wait::CommandPolicy {
            reads: &["GitHub pull request"],
            writes: &["GitHub event subscription"],
            secrets: &["GH_TOKEN", "GITHUB_TOKEN"],
            errors: Some(vec![core_error.clone()]),
            records: gh_wait::lifecycle(),
        },
        gh_wait::parley_vous_result_schema,
    )
    .expect("valid gh-wait ToolDeclaration")
}

fn snapshot_record(
    pr: &str,
    head: &str,
    outcome: &str,
    count: i32,
    pending: i32,
    trigger: &str,
    actual: Option<&str>,
) -> serde_json::Map<String, Value> {
    serde_json::from_value(json!({
        "event": "result",
        "pr": pr,
        "head": head,
        "outcome": outcome,
        "count": count,
        "pending": pending,
        "trigger": trigger,
        "actual": actual,
        "_schema": {
            "id": gh_wait::WaitSnapshot::RESULT_REF.id,
            "version": gh_wait::WaitSnapshot::RESULT_REF.version
        }
    }))
    .expect("snapshot JSON object")
}

fn render_snapshot_human(record: &serde_json::Map<String, Value>) -> Option<String> {
    let pr = record.get("pr")?.as_str()?;
    let head = record.get("head")?.as_str()?;
    let short_head = head.get(..8).unwrap_or(head);
    let outcome = record.get("outcome")?.as_str()?;
    let count = record.get("count")?.as_i64()?;
    let pending = record.get("pending")?.as_i64()?;
    Some(format!(
        "{pr}  {short_head}  {outcome}  (observed {count}, pending {pending})\n"
    ))
}

struct TempCaseDir(PathBuf);

impl TempCaseDir {
    fn new(label: &str) -> Self {
        let seq = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "wesley-gh-wait-acc-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("state")).expect("create state dir");
        std::fs::create_dir_all(path.join("work")).expect("create work dir");
        Self(path)
    }

    fn root(&self) -> &Path {
        &self.0
    }

    fn state_dir(&self) -> PathBuf {
        self.0.join("state")
    }

    fn work_dir(&self) -> PathBuf {
        self.0.join("work")
    }
}

impl Drop for TempCaseDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn collect_files_recursively(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_recursively(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn find_single_receipt(dir: &Path) -> PathBuf {
    let mut files = Vec::new();
    collect_files_recursively(dir, &mut files);
    let receipts: Vec<PathBuf> = files
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .collect();
    assert_eq!(
        receipts.len(),
        1,
        "expected exactly one .jsonl receipt file, found: {receipts:?}"
    );
    receipts.into_iter().next().expect("single receipt")
}

fn read_receipt_clean(receipt_path: &Path) -> FileRead {
    let fs = NativeFilesystem::default();
    let env = NativeEnvironment;
    let path_str = receipt_path.to_str().expect("receipt path is valid UTF-8");
    let read = read_receipt_file(&fs, &env, path_str, &ReadOptions::default())
        .unwrap_or_else(|err| panic!("read_receipt_file failed for {path_str}: {err:?}"));
    assert!(
        read.defects.is_empty(),
        "expected zero reader defects in {path_str}, found: {:?}",
        read.defects
    );
    for record in &read.records {
        assert!(
            record.violations.is_empty(),
            "expected zero integer-bound violations in {path_str} line {}, found: {:?}",
            record.line,
            record.violations
        );
    }
    read
}

fn run_child_case(test_name: &str, case: &str) -> (Output, TempCaseDir) {
    let dir = TempCaseDir::new(case);
    let output = Command::new(std::env::current_exe().expect("current test binary"))
        .current_dir(dir.work_dir())
        .args(["--exact", test_name, "--nocapture"])
        .env(CASE_ENV, case)
        .env("XDG_STATE_HOME", dir.state_dir())
        .env("HOME", dir.work_dir())
        .output()
        .expect("spawn child test process");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "child case `{case}` failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    (output, dir)
}

// ---------------------------------------------------------------------------
// 1. Parser contract, defaults, overrides, and policy metadata
// ---------------------------------------------------------------------------

#[test]
fn generated_parser_and_tool_declaration_match_gh_wait_contract() {
    assert_eq!(gh_wait::TOOL, "gh-wait");
    assert_eq!(gh_wait::VERSION, "0.1.0");
    assert_eq!(gh_wait::COMMANDS.len(), 2);

    let checks_cmd = gh_wait::lookup("checks").expect("checks command");
    let review_cmd = gh_wait::lookup("review").expect("review command");
    for cmd in [checks_cmd, review_cmd] {
        assert!(cmd.network, "{} must declare network: true", cmd.id);
        assert!(!cmd.idempotent, "{} must declare idempotent: false", cmd.id);
        assert_eq!(cmd.emits, &[gh_wait::WaitSnapshot::RESULT_REF]);
    }

    // ToolDeclaration with gh-wait policy: reads, writes, secrets, retention: 100.
    let tool = gh_wait_tool_declaration();
    assert_eq!(tool.tool, "gh-wait");
    assert_eq!(tool.version, "0.1.0");
    assert_eq!(tool.retention.as_ref().map(|r| r.count), Some(100));
    assert_eq!(tool.commands.len(), 2);
    for cmd in &tool.commands {
        assert_eq!(cmd.effects.reads, ["GitHub pull request"]);
        assert_eq!(cmd.effects.writes, ["GitHub event subscription"]);
        assert!(cmd.effects.network);
        assert!(!cmd.effects.idempotent);
        assert_eq!(cmd.secrets, ["GH_TOKEN", "GITHUB_TOKEN"]);
        assert!(
            cmd.emits
                .iter()
                .any(|e| e.id == "gh-wait.snapshot" && e.version == "1.0.0"),
            "command {} must declare gh-wait.snapshot@1.0.0",
            cmd.name
        );
    }

    // `checks` default timeout 1800 and explicit override.
    let parsed_checks = gh_wait::parse_cli(&[
        "checks".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_UPPER.to_owned(),
    ])
    .expect("valid checks invocation");
    assert_eq!(
        parsed_checks,
        gh_wait::CliAction::Command(gh_wait::CliArgs::Checks(gh_wait::ChecksArgs {
            url: SAMPLE_URL.to_owned(),
            head: SAMPLE_SHA_UPPER.to_owned(),
            timeout: 1800,
        }))
    );

    let parsed_checks_override = gh_wait::parse_cli(&[
        "checks".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_LOWER.to_owned(),
        "--timeout".to_owned(),
        "300".to_owned(),
    ])
    .expect("valid checks with explicit timeout");
    assert_eq!(
        parsed_checks_override,
        gh_wait::CliAction::Command(gh_wait::CliArgs::Checks(gh_wait::ChecksArgs {
            url: SAMPLE_URL.to_owned(),
            head: SAMPLE_SHA_LOWER.to_owned(),
            timeout: 300,
        }))
    );

    // `review` default timeout 1800 and explicit override.
    let parsed_review = gh_wait::parse_cli(&[
        "review".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_UPPER.to_owned(),
        "--by".to_owned(),
        "Dependabot[bot]".to_owned(),
    ])
    .expect("valid review invocation");
    assert_eq!(
        parsed_review,
        gh_wait::CliAction::Command(gh_wait::CliArgs::Review(gh_wait::ReviewArgs {
            url: SAMPLE_URL.to_owned(),
            by: "Dependabot[bot]".to_owned(),
            head: SAMPLE_SHA_UPPER.to_owned(),
            timeout: 1800,
        }))
    );

    let parsed_review_override = gh_wait::parse_cli(&[
        "review".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_LOWER.to_owned(),
        "--by".to_owned(),
        "flyingrobots".to_owned(),
        "--timeout=45".to_owned(),
    ])
    .expect("valid review with explicit timeout");
    assert_eq!(
        parsed_review_override,
        gh_wait::CliAction::Command(gh_wait::CliArgs::Review(gh_wait::ReviewArgs {
            url: SAMPLE_URL.to_owned(),
            by: "flyingrobots".to_owned(),
            head: SAMPLE_SHA_LOWER.to_owned(),
            timeout: 45,
        }))
    );

    // `--by` on `checks` rejected by generated parser as `cli.unknown_option`.
    let by_on_checks = gh_wait::parse_cli(&[
        "checks".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_LOWER.to_owned(),
        "--by".to_owned(),
        "flyingrobots".to_owned(),
    ])
    .expect_err("--by must be rejected on checks");
    assert_eq!(by_on_checks.diagnostic.code(), "cli.unknown_option");

    // Missing `--by` on `review` rejected by generated parser as `cli.missing_required`.
    let missing_by_on_review = gh_wait::parse_cli(&[
        "review".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_LOWER.to_owned(),
    ])
    .expect_err("missing --by must be rejected on review");
    assert_eq!(
        missing_by_on_review.diagnostic.code(),
        "cli.missing_required"
    );
}

// ---------------------------------------------------------------------------
// 2. Application-level validation boundary cleanly OUTSIDE generated parser
// ---------------------------------------------------------------------------

#[test]
fn application_validation_boundary_enforces_domain_rules_outside_generated_parser() {
    // Valid domain inputs normalize SHA and login to lowercase.
    let gh_wait::CliAction::Command(valid_review) = gh_wait::parse_cli(&[
        "review".to_owned(),
        SAMPLE_URL.to_owned(),
        "--head".to_owned(),
        SAMPLE_SHA_UPPER.to_owned(),
        "--by".to_owned(),
        "Dependabot[bot]".to_owned(),
        "--timeout".to_owned(),
        "86400".to_owned(),
    ])
    .expect("valid review") else {
        panic!("expected CliAction::Command");
    };
    let validated = validate_gh_wait_args(&valid_review).expect("valid domain args");
    assert_eq!(
        validated,
        ValidatedGhWaitArgs::Review {
            pr: ValidatedPrUrl {
                owner: "flyingrobots".to_owned(),
                repo: "wesley-cli".to_owned(),
                number: 45,
            },
            head: SAMPLE_SHA_LOWER.to_owned(),
            by: "dependabot[bot]".to_owned(),
            timeout: 86_400,
        }
    );

    // Timeout out-of-range values (0, -1, 86401) PASS the generated cli/v1 i32 grammar
    // and are rejected cleanly by the application-level validator.
    for bad_timeout in ["0", "-1", "86401"] {
        let gh_wait::CliAction::Command(parsed) = gh_wait::parse_cli(&[
            "checks".to_owned(),
            SAMPLE_URL.to_owned(),
            "--head".to_owned(),
            SAMPLE_SHA_LOWER.to_owned(),
            "--timeout".to_owned(),
            bad_timeout.to_owned(),
        ])
        .unwrap_or_else(|err| {
            panic!("generated cli/v1 parser must accept i32 timeout `{bad_timeout}`, got {err:?}")
        }) else {
            panic!("expected CliAction::Command");
        };
        let err = validate_gh_wait_args(&parsed).expect_err(&format!(
            "app validator must reject timeout `{bad_timeout}`"
        ));
        assert_eq!(err.field, "timeout");
    }

    // Invalid PR URLs pass cli/v1 String grammar and fail app validation.
    for bad_url in [
        "http://github.com/flyingrobots/wesley-cli/pull/45",
        "https://gitlab.com/flyingrobots/wesley-cli/pull/45",
        "https://github.com/flyingrobots/wesley-cli/issues/45",
        "https://github.com/flyingrobots/wesley-cli/pull/0",
        "https://github.com/flyingrobots/wesley-cli/pull/2147483648",
        "https://github.com/-bad/wesley-cli/pull/45",
        "not-a-url",
    ] {
        let gh_wait::CliAction::Command(parsed) = gh_wait::parse_cli(&[
            "checks".to_owned(),
            bad_url.to_owned(),
            "--head".to_owned(),
            SAMPLE_SHA_LOWER.to_owned(),
        ])
        .expect("cli/v1 String accepts any non-empty URL string") else {
            panic!("expected CliAction::Command");
        };
        let err = validate_gh_wait_args(&parsed)
            .expect_err(&format!("app validator must reject PR URL `{bad_url}`"));
        assert_eq!(err.field, "url");
    }

    // Invalid SHAs pass cli/v1 String grammar and fail app validation.
    for bad_sha in [
        "deadbeef",
        "deadbeef0123456789abcdef0123456789abcde",
        "deadbeef0123456789abcdef0123456789abcdef0",
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        let gh_wait::CliAction::Command(parsed) = gh_wait::parse_cli(&[
            "checks".to_owned(),
            SAMPLE_URL.to_owned(),
            "--head".to_owned(),
            bad_sha.to_owned(),
        ])
        .expect("cli/v1 String accepts any SHA string") else {
            panic!("expected CliAction::Command");
        };
        let err = validate_gh_wait_args(&parsed)
            .expect_err(&format!("app validator must reject SHA `{bad_sha}`"));
        assert_eq!(err.field, "head");
    }

    // Invalid GitHub logins pass cli/v1 String grammar (using `--by=<value>` so leading `-`
    // is parsed as a value, not a flag) and fail app validation.
    for bad_login in ["", "-octocat", "[bot]", "octo_cat", "octo cat", "bot[bot]x"] {
        let gh_wait::CliAction::Command(parsed) = gh_wait::parse_cli(&[
            "review".to_owned(),
            SAMPLE_URL.to_owned(),
            "--head".to_owned(),
            SAMPLE_SHA_LOWER.to_owned(),
            format!("--by={bad_login}"),
        ])
        .expect("cli/v1 String accepts any login string") else {
            panic!("expected CliAction::Command");
        };
        let err = validate_gh_wait_args(&parsed)
            .expect_err(&format!("app validator must reject login `{bad_login}`"));
        assert_eq!(err.field, "by");
    }
}

// ---------------------------------------------------------------------------
// 3. End-to-end real Parley-vous execution: checks, review, human rendering,
//    schema/help discovery, wire-envelope validation, and startup failures
// ---------------------------------------------------------------------------

#[test]
fn gh_wait_end_to_end_parley_vous_checks_review_and_receipt_validation() {
    if let Ok(case) = std::env::var(CASE_ENV) {
        let tool = gh_wait_tool_declaration();
        let mut adapter = Adapter::new().expect("adapter");
        let argv: Vec<String> = match case.as_str() {
            "checks" => vec![
                "checks".to_owned(),
                SAMPLE_URL.to_owned(),
                "--head".to_owned(),
                SAMPLE_SHA_UPPER.to_owned(),
            ],
            "review" => vec![
                "review".to_owned(),
                SAMPLE_URL.to_owned(),
                "--head".to_owned(),
                SAMPLE_SHA_UPPER.to_owned(),
                "--by".to_owned(),
                "OctoCat".to_owned(),
                "--timeout".to_owned(),
                "600".to_owned(),
            ],
            other => panic!("unexpected case: {other}"),
        };

        let outcome =
            gh_wait::run_with_adapter(&mut adapter, &tool, &argv, |api, run, cmd, cli_args| {
                let validated = validate_gh_wait_args(&cli_args).expect("domain args valid");
                let record = match validated {
                    ValidatedGhWaitArgs::Checks { pr, head, timeout } => {
                        assert_eq!(cmd.id, "checks");
                        assert_eq!(timeout, 1800);
                        snapshot_record(&pr.pr_ref(), &head, "PASSED", 4, 0, "EVENT", None)
                    }
                    ValidatedGhWaitArgs::Review {
                        pr,
                        head,
                        by,
                        timeout,
                    } => {
                        assert_eq!(cmd.id, "review");
                        assert_eq!(by, "octocat");
                        assert_eq!(timeout, 600);
                        snapshot_record(
                            &pr.pr_ref(),
                            &head,
                            "REVIEWED",
                            1,
                            0,
                            "EVENT",
                            Some("APPROVED"),
                        )
                    }
                };
                let emit = api.emit(
                    run,
                    &EmitRequest {
                        record,
                        receipt_extra: None,
                        route: Route::Stdout,
                    },
                )?;
                assert_eq!(emit.outcome.code, RECORD_WRITTEN);
                Ok(0)
            })
            .expect("run_with_adapter");
        assert_eq!(outcome.exit_status(), 0);
        return;
    }

    // Compile Draft 2020-12 wire-envelope JSON Schema for gh-wait.snapshot@1.0.0.
    let wire_schema = gh_wait::parley_vous_result_schema(&gh_wait::WaitSnapshot::RESULT_REF)
        .expect("wire schema for WaitSnapshot");
    assert!(
        jsonschema::draft202012::meta::is_valid(&wire_schema),
        "wire schema must be valid Draft 2020-12"
    );
    let validator =
        jsonschema::draft202012::new(&wire_schema).expect("compile Draft 2020-12 wire schema");

    for (case, expected_outcome, expected_resolved) in [
        (
            "checks",
            "PASSED",
            json!({
                "command": "checks",
                "args": {
                    "url": SAMPLE_URL,
                    "head": SAMPLE_SHA_UPPER,
                    "timeout": 1800
                }
            }),
        ),
        (
            "review",
            "REVIEWED",
            json!({
                "command": "review",
                "args": {
                    "url": SAMPLE_URL,
                    "by": "OctoCat",
                    "head": SAMPLE_SHA_UPPER,
                    "timeout": 600
                }
            }),
        ),
    ] {
        let (output, dir) = run_child_case(
            "gh_wait_end_to_end_parley_vous_checks_review_and_receipt_validation",
            case,
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let snapshot_line = stdout
            .lines()
            .find(|line| line.contains("\"gh-wait.snapshot\""))
            .unwrap_or_else(|| panic!("case `{case}` missing snapshot JSONL on stdout:\n{stdout}"));
        let snapshot: Value = serde_json::from_str(snapshot_line).expect("parse snapshot JSONL");
        assert!(
            validator.is_valid(&snapshot),
            "case `{case}` stdout snapshot failed wire-envelope schema validation: {snapshot}"
        );
        assert_eq!(snapshot["outcome"], json!(expected_outcome));
        assert_eq!(snapshot["head"], json!(SAMPLE_SHA_LOWER));
        assert_eq!(snapshot["pr"], json!("flyingrobots/wesley-cli#45"));

        // Calibration: mutated identity or invalid enum value must fail schema validation.
        let mut bad_outcome = snapshot.clone();
        bad_outcome["outcome"] = json!("BOGUS_OUTCOME");
        assert!(!validator.is_valid(&bad_outcome));

        let receipt_path = find_single_receipt(dir.root());
        let read = read_receipt_clean(&receipt_path);
        let head = read
            .records
            .iter()
            .find(|r| r.value.get("event") == Some(&json!("receipt.head")))
            .expect("receipt.head record");
        assert_eq!(head.value["resolved"], expected_resolved);

        let receipt_snapshot = read
            .records
            .iter()
            .find(|r| r.value.pointer("/_schema/id") == Some(&json!("gh-wait.snapshot")))
            .expect("gh-wait.snapshot record in receipt");
        assert!(
            validator.is_valid(&receipt_snapshot.value),
            "case `{case}` receipt snapshot failed wire-envelope schema validation"
        );
    }
}

#[test]
fn gh_wait_human_and_humanize_rendering_formats_snapshot_and_writes_clean_receipt() {
    if let Ok(case) = std::env::var(CASE_ENV) {
        let flag = match case.as_str() {
            "human" => "--human",
            "humanize" => "--humanize",
            other => panic!("unexpected case: {other}"),
        };
        let tool = gh_wait_tool_declaration();
        let mut adapter = Adapter::with_callbacks::<std::convert::Infallible>(|slot, req| {
            assert_eq!(slot, 1);
            assert_eq!(req.contract, HookContract::HumanV1);
            let schema_id = req
                .record
                .get("_schema")
                .and_then(|s| s.get("id"))
                .and_then(Value::as_str);
            if schema_id == Some(gh_wait::WaitSnapshot::RESULT_REF.id) {
                let rendered =
                    render_snapshot_human(&req.record).expect("render gh-wait.snapshot human line");
                Ok(HookReply {
                    contract: HookContract::HumanV1,
                    action: HookAction::Render,
                    text: Some(rendered),
                    record: None,
                    diagnostic: None,
                })
            } else {
                Ok(HookReply {
                    contract: HookContract::HumanV1,
                    action: HookAction::DefaultProse,
                    text: None,
                    record: None,
                    diagnostic: None,
                })
            }
        })
        .expect("adapter with callbacks");

        let argv = vec![
            flag.to_owned(),
            "checks".to_owned(),
            SAMPLE_URL.to_owned(),
            "--head".to_owned(),
            SAMPLE_SHA_UPPER.to_owned(),
        ];
        let gh_wait::PreparedRun::Invoke {
            command,
            args,
            mut config,
        } = gh_wait::prepare_run(&argv)
        else {
            panic!("expected PreparedRun::Invoke for {flag}");
        };
        assert_eq!(command.id, "checks");
        let ValidatedGhWaitArgs::Checks { pr, head, .. } =
            validate_gh_wait_args(&args).expect("valid domain args")
        else {
            panic!("expected Checks");
        };
        config.human_renderer = Some(HumanRenderer {
            slot: 1,
            verbatim: Some(true),
        });

        let handled = adapter
            .run(&tool, &config, |api, run| {
                let emit = api.emit(
                    run,
                    &EmitRequest {
                        record: snapshot_record(&pr.pr_ref(), &head, "PASSED", 4, 0, "EVENT", None),
                        receipt_extra: None,
                        route: Route::Stdout,
                    },
                )?;
                assert_eq!(emit.outcome.code, RECORD_WRITTEN);
                Ok(0)
            })
            .expect("adapter run");
        assert_eq!(handled.end.as_ref().and_then(|e| e.status), Some(0));
        return;
    }

    for case in ["human", "humanize"] {
        let (output, dir) = run_child_case(
            "gh_wait_human_and_humanize_rendering_formats_snapshot_and_writes_clean_receipt",
            case,
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let expected_line = "flyingrobots/wesley-cli#45  deadbeef  PASSED  (observed 4, pending 0)";
        assert!(
            stdout.contains(expected_line),
            "case `{case}` must render `{expected_line}` on stdout, got:\n{stdout}"
        );
        assert!(
            !stdout.contains("\"gh-wait.snapshot\""),
            "case `{case}` must not leak raw JSONL on stdout in human mode, got:\n{stdout}"
        );

        let receipt_path = find_single_receipt(dir.root());
        let read = read_receipt_clean(&receipt_path);
        assert!(
            read.records
                .iter()
                .any(|r| r.value.pointer("/_schema/id") == Some(&json!("gh-wait.snapshot"))),
            "case `{case}` must still record gh-wait.snapshot in receipt"
        );
    }
}

#[test]
fn gh_wait_discovery_and_startup_failures_for_cli_and_domain_errors() {
    if let Ok(case) = std::env::var(CASE_ENV) {
        let tool = gh_wait_tool_declaration();
        let mut adapter = Adapter::new().expect("adapter");
        match case.as_str() {
            "schema" | "help" => {
                let flag = if case == "schema" {
                    "--schema"
                } else {
                    "--help"
                };
                let outcome = gh_wait::run_with_adapter(
                    &mut adapter,
                    &tool,
                    &[flag.to_owned()],
                    |_api, _run, _cmd, _args| {
                        panic!("handler must not run during {flag} discovery");
                    },
                )
                .expect("discovery run");
                assert_eq!(outcome.exit_status(), 0);
                let gh_wait::RunOutcome::Handled(handled) = outcome else {
                    panic!("expected Handled");
                };
                assert_eq!(handled.start.outcome.code, RUN_DISCOVERED);
            }
            "by_on_checks" => {
                let argv = vec![
                    "checks".to_owned(),
                    SAMPLE_URL.to_owned(),
                    "--head".to_owned(),
                    SAMPLE_SHA_LOWER.to_owned(),
                    "--by".to_owned(),
                    "flyingrobots".to_owned(),
                ];
                let outcome = gh_wait::run_with_adapter(
                    &mut adapter,
                    &tool,
                    &argv,
                    |_api, _run, _cmd, _args| {
                        panic!("handler must not run when --by is passed to checks");
                    },
                )
                .expect("startup failed outcome");
                assert_eq!(outcome.exit_status(), 3);
                let gh_wait::RunOutcome::StartupFailed { error, failure, .. } = outcome else {
                    panic!("expected StartupFailed");
                };
                assert_eq!(error.diagnostic.code(), "cli.unknown_option");
                assert_eq!(failure.schema.id, "parley-vous.startup.failed");
            }
            "missing_by_on_review" => {
                let argv = vec![
                    "review".to_owned(),
                    SAMPLE_URL.to_owned(),
                    "--head".to_owned(),
                    SAMPLE_SHA_LOWER.to_owned(),
                ];
                let outcome = gh_wait::run_with_adapter(
                    &mut adapter,
                    &tool,
                    &argv,
                    |_api, _run, _cmd, _args| {
                        panic!("handler must not run when --by is missing on review");
                    },
                )
                .expect("startup failed outcome");
                assert_eq!(outcome.exit_status(), 3);
                let gh_wait::RunOutcome::StartupFailed { error, failure, .. } = outcome else {
                    panic!("expected StartupFailed");
                };
                assert_eq!(error.diagnostic.code(), "cli.missing_required");
                assert_eq!(failure.schema.id, "parley-vous.startup.failed");
            }
            "domain_timeout_zero" | "domain_bad_sha" => {
                let argv = if case == "domain_timeout_zero" {
                    vec![
                        "checks".to_owned(),
                        SAMPLE_URL.to_owned(),
                        "--head".to_owned(),
                        SAMPLE_SHA_LOWER.to_owned(),
                        "--timeout".to_owned(),
                        "0".to_owned(),
                    ]
                } else {
                    vec![
                        "checks".to_owned(),
                        SAMPLE_URL.to_owned(),
                        "--head".to_owned(),
                        "shortsha".to_owned(),
                    ]
                };
                // Generated parser succeeds; application validator rejects BEFORE adapter.run.
                let gh_wait::PreparedRun::Invoke { args, .. } = gh_wait::prepare_run(&argv) else {
                    panic!("generated parser must succeed for domain-invalid `{case}`");
                };
                let err = validate_gh_wait_args(&args)
                    .expect_err("application validator must reject invalid domain input");
                let (failure, status) = emit_domain_startup_failure(&mut adapter, &err, false);
                assert_eq!(status, 3);
                assert_eq!(failure.schema.id, "parley-vous.startup.failed");
                assert_eq!(failure.code, "startup.arguments_invalid");
            }
            other => panic!("unexpected case: {other}"),
        }
        return;
    }

    // Verify --schema discovery advertises checks & review with gh-wait policy and gh-wait.snapshot@1.0.0.
    let (schema_out, schema_dir) = run_child_case(
        "gh_wait_discovery_and_startup_failures_for_cli_and_domain_errors",
        "schema",
    );
    let schema_stdout = String::from_utf8_lossy(&schema_out.stdout);
    let schema_records: Vec<Value> = schema_stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect();
    let command_records: Vec<&Value> = schema_records
        .iter()
        .filter(|rec| rec.get("event") == Some(&json!("command")))
        .collect();
    assert_eq!(
        command_records.len(),
        2,
        "expected 2 command discovery records"
    );
    for cmd in &command_records {
        assert_eq!(cmd["effects"]["reads"], json!(["GitHub pull request"]));
        assert_eq!(
            cmd["effects"]["writes"],
            json!(["GitHub event subscription"])
        );
        assert_eq!(cmd["effects"]["network"], json!(true));
        assert_eq!(cmd["effects"]["idempotent"], json!(false));
        assert_eq!(cmd["secrets"], json!(["GH_TOKEN", "GITHUB_TOKEN"]));
    }
    assert!(
        schema_records.iter().any(|rec| {
            rec.get("event") == Some(&json!("schema"))
                && rec.get("id") == Some(&json!("gh-wait.snapshot"))
                && rec.get("version") == Some(&json!("1.0.0"))
        }),
        "expected gh-wait.snapshot@1.0.0 schema record in --schema output"
    );
    let schema_receipt = find_single_receipt(schema_dir.root());
    let _ = read_receipt_clean(&schema_receipt);

    // Verify --help discovery produces a clean receipt without running the handler.
    let (_help_out, help_dir) = run_child_case(
        "gh_wait_discovery_and_startup_failures_for_cli_and_domain_errors",
        "help",
    );
    let help_receipt = find_single_receipt(help_dir.root());
    let _ = read_receipt_clean(&help_receipt);

    // Verify both CLI parser startup failures and application-level domain startup failures
    // emit `parley-vous.startup.failed` on stderr and create zero receipt files.
    for case in [
        "by_on_checks",
        "missing_by_on_review",
        "domain_timeout_zero",
        "domain_bad_sha",
    ] {
        let (output, dir) = run_child_case(
            "gh_wait_discovery_and_startup_failures_for_cli_and_domain_errors",
            case,
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let failure_line = stderr
            .lines()
            .find(|line| line.contains("\"parley-vous.startup.failed\""))
            .unwrap_or_else(|| {
                panic!("case `{case}` must emit parley-vous.startup.failed on stderr:\n{stderr}")
            });
        let failure: Value = serde_json::from_str(failure_line).expect("parse startup.failed");
        assert_eq!(failure["event"], json!("startup.failed"));
        assert_eq!(failure["code"], json!("startup.arguments_invalid"));
        assert_eq!(
            failure["_schema"]["id"],
            json!("parley-vous.startup.failed")
        );

        let mut files = Vec::new();
        collect_files_recursively(dir.root(), &mut files);
        assert!(
            files.is_empty(),
            "case `{case}` startup failure must not create any receipt, found: {files:?}"
        );
    }
}
