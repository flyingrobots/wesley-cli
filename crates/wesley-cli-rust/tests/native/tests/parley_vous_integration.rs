//! End-to-end integration tests exercising generated Rust Parley-vous bindings
//! against the real pinned `parley-vous` writer and history reader.
#![forbid(unsafe_code)]

use native_binding_test::rich_commands;
use parley_vous::bridge::{
    DeclaredType, EmitRequest, HookAction, HookContract, HookReply, HumanRenderer, RECORD_WRITTEN,
    Route, ToolDeclaration,
};
use parley_vous::read::{FileRead, ReadOptions, read_receipt_file};
use parley_vous::{Adapter, NativeEnvironment, NativeFilesystem};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const CASE_ENV: &str = "WESLEY_NATIVE_INTEGRATION_CASE";
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempCaseDir(PathBuf);

impl TempCaseDir {
    fn new(label: &str) -> Self {
        let seq = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "wesley-native-int-{label}-{}-{seq}",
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

fn rich_tool_declaration() -> ToolDeclaration {
    let core_error = DeclaredType {
        id: "parley-vous.error".to_owned(),
        version: "1.0.0".to_owned(),
        schema: None,
    };
    rich_commands::tool_declaration(
        Some(100),
        |_cmd| rich_commands::CommandPolicy {
            reads: &["github.api"],
            writes: &[],
            secrets: &["GH_TOKEN", "GITHUB_TOKEN"],
            errors: Some(vec![core_error.clone()]),
            records: rich_commands::lifecycle(),
        },
        rich_commands::parley_vous_result_schema,
    )
    .expect("valid rich tool declaration")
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
    receipts.into_iter().next().unwrap()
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

fn wait_result_record(passed: bool) -> serde_json::Map<String, Value> {
    serde_json::from_value(json!({
        "event": "result",
        "passed": passed,
        "_schema": {
            "id": rich_commands::WaitResult::RESULT_REF.id,
            "version": rich_commands::WaitResult::RESULT_REF.version
        }
    }))
    .expect("result object")
}

#[test]
fn human_rendering_hook_renders_custom_prose_and_writes_valid_receipt_for_human_and_humanize() {
    if let Ok(case) = std::env::var(CASE_ENV) {
        let flag = match case.as_str() {
            "human" => "--human",
            "humanize" => "--humanize",
            other => panic!("unexpected case: {other}"),
        };
        let tool = rich_tool_declaration();
        let mut adapter = Adapter::with_callbacks::<std::convert::Infallible>(|slot, req| {
            assert_eq!(slot, 1);
            assert_eq!(req.contract, HookContract::HumanV1);
            let schema_id = req
                .record
                .get("_schema")
                .and_then(|s| s.get("id"))
                .and_then(Value::as_str);
            if schema_id == Some(rich_commands::WaitResult::RESULT_REF.id) {
                let passed = req
                    .record
                    .get("passed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(HookReply {
                    contract: HookContract::HumanV1,
                    action: HookAction::Render,
                    text: Some(format!("CUSTOM HUMAN: pr.wait passed={passed}\n")),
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
            "pr".to_owned(),
            "wait".to_owned(),
            "42".to_owned(),
            "--interval=5".to_owned(),
        ];
        let rich_commands::PreparedRun::Invoke {
            command,
            args,
            mut config,
        } = rich_commands::prepare_run(&argv)
        else {
            panic!("expected PreparedRun::Invoke for {flag}");
        };
        assert_eq!(command.id, "pr.wait");
        assert!(matches!(args, rich_commands::CliArgs::PrWait(_)));
        config.human_renderer = Some(HumanRenderer {
            slot: 1,
            verbatim: Some(true),
        });

        let handled = adapter
            .run(&tool, &config, |api, run| {
                let emit = api.emit(
                    run,
                    &EmitRequest {
                        record: wait_result_record(true),
                        receipt_extra: None,
                        route: Route::Stdout,
                    },
                )?;
                assert_eq!(emit.outcome.code, RECORD_WRITTEN);
                Ok(0)
            })
            .expect("adapter run");
        assert_eq!(handled.end.as_ref().and_then(|end| end.status), Some(0));
        return;
    }

    for case in ["human", "humanize"] {
        let (output, dir) = run_child_case(
            "human_rendering_hook_renders_custom_prose_and_writes_valid_receipt_for_human_and_humanize",
            case,
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("CUSTOM HUMAN: pr.wait passed=true"),
            "case `{case}` must render custom human prose on stdout, got:\n{stdout}"
        );
        assert!(
            !stdout.contains("\"gh-wait.pr.result\""),
            "case `{case}` must not leak raw result JSONL on stdout in human mode, got:\n{stdout}"
        );

        let receipt_path = find_single_receipt(dir.root());
        let read = read_receipt_clean(&receipt_path);
        let head = read
            .records
            .iter()
            .find(|r| r.value.get("event") == Some(&json!("receipt.head")))
            .expect("receipt.head record");
        assert_eq!(
            head.value["resolved"],
            json!({
                "command": "pr.wait",
                "args": {
                    "pr": 42,
                    "mode": "REQUIRED",
                    "interval": 5
                }
            })
        );
        let result_rec = read
            .records
            .iter()
            .find(|r| r.value.pointer("/_schema/id") == Some(&json!("gh-wait.pr.result")))
            .expect("result record in receipt");
        assert_eq!(result_rec.value["passed"], json!(true));
    }
}

#[test]
fn human_and_humanize_after_double_dash_are_literal_positionals_not_writer_flags() {
    if std::env::var(CASE_ENV).as_deref() == Ok("after_dash") {
        let argv = vec![
            "pr".to_owned(),
            "wait".to_owned(),
            "42".to_owned(),
            "--".to_owned(),
            "--human".to_owned(),
            "--humanize".to_owned(),
        ];
        let stripped = rich_commands::strip_writer_flags(&argv);
        assert!(
            !stripped.flags.human,
            "--human/--humanize after -- must not set flags.human"
        );
        assert_eq!(
            stripped.argv,
            vec!["pr", "wait", "42", "--", "--human", "--humanize"]
        );

        let rich_commands::PreparedRun::Invoke {
            command,
            args,
            mut config,
        } = rich_commands::prepare_run(&argv)
        else {
            panic!("expected PreparedRun::Invoke");
        };
        assert_eq!(command.id, "pr.wait");
        let rich_commands::CliArgs::PrWait(pr_args) = args else {
            panic!("expected PrWait");
        };
        assert_eq!(
            pr_args.checks,
            Some(vec!["--human".to_owned(), "--humanize".to_owned()])
        );

        // Even with a human renderer slot registered, it must NOT fire because
        // `--human`/`--humanize` appeared after `--`.
        let tool = rich_tool_declaration();
        let mut adapter = Adapter::with_callbacks::<std::convert::Infallible>(|_slot, _req| {
            panic!("human renderer callback must not fire when --human/--humanize appear after --");
        })
        .expect("adapter with callbacks");
        config.human_renderer = Some(HumanRenderer {
            slot: 1,
            verbatim: None,
        });

        let handled = adapter
            .run(&tool, &config, |api, run| {
                let emit = api.emit(
                    run,
                    &EmitRequest {
                        record: wait_result_record(true),
                        receipt_extra: None,
                        route: Route::Stdout,
                    },
                )?;
                assert_eq!(emit.outcome.code, RECORD_WRITTEN);
                Ok(0)
            })
            .expect("adapter run");
        assert_eq!(handled.end.as_ref().and_then(|end| end.status), Some(0));
        return;
    }

    let (output, dir) = run_child_case(
        "human_and_humanize_after_double_dash_are_literal_positionals_not_writer_flags",
        "after_dash",
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let result_line = stdout
        .lines()
        .find(|line| line.contains("\"gh-wait.pr.result\""))
        .unwrap_or_else(|| {
            panic!("expected JSONL result line on stdout (not human mode), got:\n{stdout}")
        });
    let parsed: Value = serde_json::from_str(result_line).expect("valid JSONL result line");
    assert_eq!(parsed["passed"], json!(true));

    let receipt_path = find_single_receipt(dir.root());
    let read = read_receipt_clean(&receipt_path);
    let head = read
        .records
        .iter()
        .find(|r| r.value.get("event") == Some(&json!("receipt.head")))
        .expect("receipt.head record");
    assert_eq!(
        head.value["resolved"],
        json!({
            "command": "pr.wait",
            "args": {
                "pr": 42,
                "checks": ["--human", "--humanize"],
                "mode": "REQUIRED",
                "interval": 15
            }
        })
    );
}

#[test]
fn result_emission_validates_against_wire_envelope_schema_and_receipt_reader() {
    if std::env::var(CASE_ENV).as_deref() == Ok("result_schema") {
        let tool = rich_tool_declaration();
        let mut adapter = Adapter::new().expect("adapter");
        let argv = vec![
            "pr".to_owned(),
            "wait".to_owned(),
            "77".to_owned(),
            "--repo".to_owned(),
            "flyingrobots/wesley-cli".to_owned(),
            "--mode".to_owned(),
            "ALL".to_owned(),
            "ci/unit".to_owned(),
        ];

        let outcome =
            rich_commands::run_with_adapter(&mut adapter, &tool, &argv, |api, run, cmd, _| {
                assert_eq!(cmd.id, "pr.wait");
                let emit = api.emit(
                    run,
                    &EmitRequest {
                        record: wait_result_record(true),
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

    let (output, dir) = run_child_case(
        "result_emission_validates_against_wire_envelope_schema_and_receipt_reader",
        "result_schema",
    );

    // Compile the generated wire-envelope JSON Schema Draft 2020-12.
    let wire_schema =
        rich_commands::parley_vous_result_schema(&rich_commands::WaitResult::RESULT_REF)
            .expect("parley_vous_result_schema must return schema for WaitResult");
    assert!(
        jsonschema::draft202012::meta::is_valid(&wire_schema),
        "wire envelope schema must be valid Draft 2020-12: {wire_schema}"
    );
    let validator = jsonschema::draft202012::new(&wire_schema)
        .expect("wire envelope schema must compile under Draft 2020-12");

    // 1. Validate the emitted JSONL result line on stdout against the wire-envelope schema.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout_result_line = stdout
        .lines()
        .find(|line| line.contains("\"gh-wait.pr.result\""))
        .unwrap_or_else(|| panic!("expected result JSONL line on stdout, got:\n{stdout}"));
    let stdout_result: Value =
        serde_json::from_str(stdout_result_line).expect("parse stdout result JSONL");
    assert!(
        validator.is_valid(&stdout_result),
        "stdout result line failed wire-envelope schema validation: {stdout_result}"
    );
    // Calibration check: mutated schema identity or missing required field must fail validation.
    let mut wrong_identity = stdout_result.clone();
    wrong_identity["_schema"]["id"] = json!("gh-wait.other");
    assert!(
        !validator.is_valid(&wrong_identity),
        "wire-envelope validator must reject mismatched _schema.id"
    );

    // 2. Read the receipt file back with parley_vous::read::read_receipt_file and validate.
    let receipt_path = find_single_receipt(dir.root());
    let read = read_receipt_clean(&receipt_path);

    let head = read
        .records
        .iter()
        .find(|r| r.value.get("event") == Some(&json!("receipt.head")))
        .expect("receipt.head record");
    assert_eq!(
        head.value["resolved"],
        json!({
            "command": "pr.wait",
            "args": {
                "pr": 77,
                "checks": ["ci/unit"],
                "repo": "flyingrobots/wesley-cli",
                "mode": "ALL",
                "interval": 15
            }
        })
    );

    let receipt_result = read
        .records
        .iter()
        .find(|r| r.value.pointer("/_schema/id") == Some(&json!("gh-wait.pr.result")))
        .expect("result record in receipt");
    assert!(
        validator.is_valid(&receipt_result.value),
        "receipt result record failed wire-envelope schema validation: {}",
        receipt_result.value
    );

    let end = read
        .records
        .iter()
        .find(|r| r.value.get("event") == Some(&json!("end")))
        .expect("end record");
    assert_eq!(end.value["status"], json!(0));
}

#[test]
fn startup_failures_exit_3_emit_startup_failed_and_write_zero_receipts() {
    if let Ok(case) = std::env::var(CASE_ENV) {
        let (argv, expected_diag, expected_startup_code) = match case.as_str() {
            "invalid_int" => (
                vec![
                    "pr".to_owned(),
                    "wait".to_owned(),
                    "42".to_owned(),
                    "--interval".to_owned(),
                    "abc".to_owned(),
                ],
                "cli.invalid_type",
                "startup.arguments_invalid",
            ),
            "missing_positional" => (
                vec!["pr".to_owned(), "wait".to_owned()],
                "cli.missing_required",
                "startup.arguments_invalid",
            ),
            "missing_flag_value" => (
                vec![
                    "pr".to_owned(),
                    "wait".to_owned(),
                    "42".to_owned(),
                    "--repo".to_owned(),
                ],
                "cli.missing_value",
                "startup.arguments_invalid",
            ),
            "unknown_command" => (
                vec!["bogus".to_owned()],
                "cli.unknown_command",
                "startup.unknown_command",
            ),
            "human_invalid_int" => (
                vec![
                    "--human".to_owned(),
                    "pr".to_owned(),
                    "wait".to_owned(),
                    "42".to_owned(),
                    "--interval".to_owned(),
                    "abc".to_owned(),
                ],
                "cli.invalid_type",
                "startup.arguments_invalid",
            ),
            other => panic!("unexpected case: {other}"),
        };

        let tool = rich_tool_declaration();
        let mut adapter = Adapter::new().expect("adapter");
        let outcome = rich_commands::run_with_adapter(&mut adapter, &tool, &argv, |_, _, _, _| {
            panic!("handler must not run on startup failure `{case}`");
        })
        .expect("run_with_adapter");

        assert_eq!(outcome.exit_status(), 3);
        let rich_commands::RunOutcome::StartupFailed {
            error,
            failure,
            stderr_refused,
            ..
        } = outcome
        else {
            panic!("expected RunOutcome::StartupFailed for `{case}`");
        };
        assert!(!stderr_refused);
        assert_eq!(error.diagnostic.code(), expected_diag);
        assert_eq!(failure.schema.id, "parley-vous.startup.failed");
        assert_eq!(failure.code, expected_startup_code);
        return;
    }

    for (case, expected_code, is_human) in [
        ("invalid_int", "startup.arguments_invalid", false),
        ("missing_positional", "startup.arguments_invalid", false),
        ("missing_flag_value", "startup.arguments_invalid", false),
        ("unknown_command", "startup.unknown_command", false),
        ("human_invalid_int", "startup.arguments_invalid", true),
    ] {
        let (output, dir) = run_child_case(
            "startup_failures_exit_3_emit_startup_failed_and_write_zero_receipts",
            case,
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        if is_human {
            assert!(
                stderr.contains(&format!("{expected_code}:")),
                "human startup failure `{case}` must write prose error to stderr, got:\n{stderr}"
            );
            assert!(
                !stderr.contains("\"parley-vous.startup.failed\""),
                "human startup failure `{case}` must not emit JSONL to stderr, got:\n{stderr}"
            );
        } else {
            let line = stderr
                .lines()
                .find(|line| line.contains("\"parley-vous.startup.failed\""))
                .unwrap_or_else(|| {
                    panic!(
                        "startup failure `{case}` must emit parley-vous.startup.failed on stderr, got:\n{stderr}"
                    )
                });
            let parsed: Value = serde_json::from_str(line).expect("parse startup.failed JSONL");
            assert_eq!(parsed["event"], json!("startup.failed"));
            assert_eq!(parsed["code"], json!(expected_code));
            assert_eq!(parsed["_schema"]["id"], json!("parley-vous.startup.failed"));
        }

        let mut files = Vec::new();
        collect_files_recursively(dir.root(), &mut files);
        assert!(
            files.is_empty(),
            "startup failure `{case}` must write zero receipts, found: {files:?}"
        );
    }
}

#[test]
fn application_error_emits_parley_vous_error_and_settles_receipt_with_nonzero_status() {
    if std::env::var(CASE_ENV).as_deref() == Ok("app_error") {
        let tool = rich_tool_declaration();
        let mut adapter = Adapter::new().expect("adapter");
        let argv = vec!["pr".to_owned(), "wait".to_owned(), "42".to_owned()];

        let outcome =
            rich_commands::run_with_adapter(&mut adapter, &tool, &argv, |api, run, _, _| {
                let error_record = serde_json::from_value(json!({
                    "event": "error",
                    "code": "checks.timed_out",
                    "problem": "CI checks did not complete before timeout",
                    "remedy": "Re-run with a larger --interval or inspect failing checks",
                    "retryable": true,
                    "_schema": {
                        "id": "parley-vous.error",
                        "version": "1.0.0"
                    }
                }))
                .expect("error object");
                let emit = api.emit(
                    run,
                    &EmitRequest {
                        record: error_record,
                        receipt_extra: None,
                        route: Route::Stderr,
                    },
                )?;
                assert_eq!(emit.outcome.code, RECORD_WRITTEN);
                Ok(2)
            })
            .expect("run_with_adapter");
        assert_eq!(outcome.exit_status(), 2);
        return;
    }

    let (output, dir) = run_child_case(
        "application_error_emits_parley_vous_error_and_settles_receipt_with_nonzero_status",
        "app_error",
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    let err_line = stderr
        .lines()
        .find(|line| line.contains("\"parley-vous.error\""))
        .unwrap_or_else(|| panic!("expected parley-vous.error on stderr, got:\n{stderr}"));
    let parsed_err: Value = serde_json::from_str(err_line).expect("parse parley-vous.error");
    assert_eq!(parsed_err["event"], json!("error"));
    assert_eq!(parsed_err["code"], json!("checks.timed_out"));

    let receipt_path = find_single_receipt(dir.root());
    let read = read_receipt_clean(&receipt_path);

    let head = read
        .records
        .iter()
        .find(|r| r.value.get("event") == Some(&json!("receipt.head")))
        .expect("receipt.head record");
    assert_eq!(
        head.value["resolved"],
        json!({
            "command": "pr.wait",
            "args": {
                "pr": 42,
                "mode": "REQUIRED",
                "interval": 15
            }
        })
    );

    let recorded_err = read
        .records
        .iter()
        .find(|r| r.value.pointer("/_schema/id") == Some(&json!("parley-vous.error")))
        .expect("parley-vous.error record in receipt");
    assert_eq!(recorded_err.value["code"], json!("checks.timed_out"));

    let end = read
        .records
        .iter()
        .find(|r| r.value.get("event") == Some(&json!("end")))
        .expect("end record");
    assert_eq!(end.value["status"], json!(2));
}

#[test]
fn standalone_version_control_exits_zero_without_handler_or_receipt() {
    if std::env::var(CASE_ENV).as_deref() == Ok("version") {
        let tool = rich_tool_declaration();
        let mut adapter = Adapter::new().expect("adapter");
        let argv = vec!["--version".to_owned()];

        let outcome = rich_commands::run_with_adapter(&mut adapter, &tool, &argv, |_, _, _, _| {
            panic!("handler must not run for --version");
        })
        .expect("run_with_adapter");

        assert_eq!(outcome.exit_status(), 0);
        let rich_commands::RunOutcome::Version { version, status } = outcome else {
            panic!("expected RunOutcome::Version, got {outcome:?}");
        };
        assert_eq!(version, "0.3.0");
        assert_eq!(status, 0);
        return;
    }

    let (_output, dir) = run_child_case(
        "standalone_version_control_exits_zero_without_handler_or_receipt",
        "version",
    );

    let mut files = Vec::new();
    collect_files_recursively(dir.root(), &mut files);
    assert!(
        files.is_empty(),
        "--version must write zero receipts, found: {files:?}"
    );
}
