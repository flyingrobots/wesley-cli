//! End-to-end integration tests for the unified `wesley-cli` executable (`flyingrobots/wesley-cli#47`).
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::TempDir;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_wesley-cli")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/wesley-cli-bin sits two levels below repo root")
        .to_path_buf()
}

fn gh_wait_schema() -> PathBuf {
    repo_root().join("examples/gh-wait/gh-wait.graphql")
}

fn tool_schema() -> PathBuf {
    repo_root().join("crates/wesley-cli-rust/tests/tool.graphql")
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(bin_path())
        .args(args)
        .output()
        .expect("execute wesley-cli binary")
}

fn message_validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(include_str!("../schemas/message.json"))
        .expect("parse message schema");
    jsonschema::draft202012::new(&schema).expect("compile message schema")
}

fn parse_and_validate_jsonl(stream: &[u8]) -> Vec<Value> {
    let text = std::str::from_utf8(stream).expect("stream is valid UTF-8");
    let validator = message_validator();
    let mut lines = Vec::new();
    for line in text.lines() {
        let value: Value = serde_json::from_str(line)
            .unwrap_or_else(|err| panic!("expected JSON Line, got `{line}`: {err}"));
        if let Err(err) = validator.validate(&value) {
            panic!("JSON Line failed message schema validation: {err}\nline: {line}");
        }
        lines.push(value);
    }
    assert!(!lines.is_empty(), "expected at least one JSON Line");
    lines
}

#[test]
fn help_version_and_schema_flags_work_in_json_and_human_modes() {
    for flag in ["--help", "-h"] {
        let out = run_cli(&[flag]);
        assert!(out.status.success(), "{flag} must exit 0");
        assert!(out.stderr.is_empty(), "{flag} must leave stderr empty");
        let events = parse_and_validate_jsonl(&out.stdout);
        assert_eq!(events[0]["event"], "help");
        assert_eq!(events[1]["event"], "schema");

        let human = run_cli(&[flag, "--human"]);
        assert!(human.status.success(), "{flag} --human must exit 0");
        let stdout = String::from_utf8_lossy(&human.stdout);
        assert!(stdout.contains("wesley-cli generate"));
        assert!(stdout.contains("wesley-cli check"));
    }

    for sub in ["generate", "check"] {
        let out = run_cli(&[sub, "--help"]);
        assert!(out.status.success(), "{sub} --help must exit 0");
        let events = parse_and_validate_jsonl(&out.stdout);
        assert_eq!(events[0]["event"], "help");
    }

    for flag in ["--version", "-V"] {
        let out = run_cli(&[flag]);
        assert!(out.status.success(), "{flag} must exit 0");
        let events = parse_and_validate_jsonl(&out.stdout);
        assert_eq!(events[0]["event"], "version");
        assert_eq!(events[0]["version"], env!("CARGO_PKG_VERSION"));

        let human = run_cli(&[flag, "--human"]);
        assert!(human.status.success());
        let stdout = String::from_utf8_lossy(&human.stdout);
        assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
    }

    let schema_out = run_cli(&["--schema"]);
    assert!(schema_out.status.success());
    let events = parse_and_validate_jsonl(&schema_out.stdout);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event"], "schema");
}

#[test]
fn gh_wait_committed_examples_pass_offline_check_for_both_targets() {
    let schema = gh_wait_schema();
    let rust_dir = repo_root().join("examples/gh-wait/rust");
    let ts_dir = repo_root().join("examples/gh-wait/typescript");

    let rust_out = run_cli(&[
        "check",
        schema.to_str().expect("utf8 path"),
        "--target",
        "rust",
        "--parley-vous",
        "--out-dir",
        rust_dir.to_str().expect("utf8 path"),
    ]);
    assert!(
        rust_out.status.success(),
        "gh-wait rust check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&rust_out.stdout),
        String::from_utf8_lossy(&rust_out.stderr),
    );
    let rust_events = parse_and_validate_jsonl(&rust_out.stdout);
    assert_eq!(rust_events[0]["event"], "checked");
    assert_eq!(rust_events[0]["target"], "rust");

    let ts_out = run_cli(&[
        "check",
        schema.to_str().expect("utf8 path"),
        "--target",
        "typescript",
        "--parley-vous",
        "--out-dir",
        ts_dir.to_str().expect("utf8 path"),
    ]);
    assert!(
        ts_out.status.success(),
        "gh-wait typescript check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ts_out.stdout),
        String::from_utf8_lossy(&ts_out.stderr),
    );
    let ts_events = parse_and_validate_jsonl(&ts_out.stdout);
    assert_eq!(ts_events[0]["event"], "checked");
    assert_eq!(ts_events[0]["target"], "typescript");
    assert_eq!(
        rust_events[0]["canonFingerprint"], ts_events[0]["canonFingerprint"],
        "both targets must report the same canonFingerprint"
    );
    assert_eq!(
        rust_events[0]["sourceDigest"], ts_events[0]["sourceDigest"],
        "both targets must report the same sourceDigest"
    );
}

#[test]
fn generate_and_check_all_modes_for_rust_and_typescript() {
    let tmp = TempDir::new().expect("create temp dir");
    let schemas = [("gh-wait", gh_wait_schema()), ("tool", tool_schema())];

    for (label, schema_path) in schemas {
        let schema = schema_path.to_str().expect("utf8 schema path");

        // Rust: standalone & --parley-vous
        for (mode_name, extra_flags) in [
            ("rust-standalone", &[][..]),
            ("rust-parley", &["--parley-vous"][..]),
        ] {
            let out_dir = tmp.path().join(format!("{label}-{mode_name}"));
            let out_str = out_dir.to_str().expect("utf8 out_dir");

            let mut gen_args = vec!["generate", schema, "--target", "rust", "--out-dir", out_str];
            gen_args.extend_from_slice(extra_flags);
            let gen_out = run_cli(&gen_args);
            assert!(
                gen_out.status.success(),
                "{label} {mode_name} generate failed: {}",
                String::from_utf8_lossy(&gen_out.stderr)
            );
            let gen_events = parse_and_validate_jsonl(&gen_out.stdout);
            assert_eq!(gen_events[0]["event"], "generated");
            assert!(out_dir.join("cli.rs").is_file());
            assert!(out_dir.join("cli.provenance.json").is_file());

            let mut chk_args = vec!["check", schema, "--target", "rust", "--out-dir", out_str];
            chk_args.extend_from_slice(extra_flags);
            let chk_out = run_cli(&chk_args);
            assert!(
                chk_out.status.success(),
                "{label} {mode_name} check failed: {}",
                String::from_utf8_lossy(&chk_out.stderr)
            );
            let chk_events = parse_and_validate_jsonl(&chk_out.stdout);
            assert_eq!(chk_events[0]["event"], "checked");
        }

        // TypeScript: standalone, --parley-vous, --zod, --parley-vous --zod
        for (mode_name, extra_flags, expect_zod, expect_parley) in [
            ("ts-standalone", &[][..], false, false),
            ("ts-parley", &["--parley-vous"][..], false, true),
            ("ts-zod", &["--zod"][..], true, false),
            ("ts-both", &["--parley-vous", "--zod"][..], true, true),
        ] {
            let out_dir = tmp.path().join(format!("{label}-{mode_name}"));
            let out_str = out_dir.to_str().expect("utf8 out_dir");

            let mut gen_args = vec![
                "generate",
                schema,
                "--target",
                "typescript",
                "--out-dir",
                out_str,
            ];
            gen_args.extend_from_slice(extra_flags);
            let gen_out = run_cli(&gen_args);
            assert!(
                gen_out.status.success(),
                "{label} {mode_name} generate failed: {}",
                String::from_utf8_lossy(&gen_out.stderr)
            );
            let gen_events = parse_and_validate_jsonl(&gen_out.stdout);
            assert_eq!(gen_events[0]["event"], "generated");
            assert!(out_dir.join("cli.types.ts").is_file());
            assert!(out_dir.join("cli.parser.ts").is_file());
            assert!(out_dir.join("cli.schemas.ts").is_file());
            assert!(out_dir.join("cli.provenance.json").is_file());
            assert_eq!(out_dir.join("cli.zod.ts").is_file(), expect_zod);
            assert_eq!(out_dir.join("cli.parley.ts").is_file(), expect_parley);

            let mut chk_args = vec![
                "check",
                schema,
                "--target",
                "typescript",
                "--out-dir",
                out_str,
            ];
            chk_args.extend_from_slice(extra_flags);
            let chk_out = run_cli(&chk_args);
            assert!(
                chk_out.status.success(),
                "{label} {mode_name} check failed: {}",
                String::from_utf8_lossy(&chk_out.stderr)
            );
            let chk_events = parse_and_validate_jsonl(&chk_out.stdout);
            assert_eq!(chk_events[0]["event"], "checked");
        }
    }
}

#[test]
fn unsupported_flags_and_missing_inputs_fail_closed_before_io() {
    let tmp = TempDir::new().expect("create temp dir");
    let schema = gh_wait_schema();
    let schema_str = schema.to_str().expect("utf8 path");
    let untouched_dir = tmp.path().join("must-not-exist");
    let untouched_str = untouched_dir.to_str().expect("utf8 path");

    // --target rust --zod must fail closed for both generate and check without touching disk.
    for sub in ["generate", "check"] {
        let out = run_cli(&[
            sub,
            schema_str,
            "--target",
            "rust",
            "--zod",
            "--out-dir",
            untouched_str,
        ]);
        assert!(!out.status.success(), "{sub} --target rust --zod must fail");
        assert!(
            !untouched_dir.exists(),
            "{sub} --target rust --zod must not create --out-dir"
        );
        let events = parse_and_validate_jsonl(&out.stderr);
        assert_eq!(events[0]["event"], "error");
        let msg = events[0]["message"].as_str().expect("error message");
        assert!(
            msg.contains("--zod") && msg.contains("rust"),
            "diagnostic should explain --zod is unsupported for rust: {msg}"
        );
    }

    // Other invalid invocations must fail closed with schema-valid JSON error lines.
    let missing_file = tmp.path().join("does-not-exist.graphql");
    let missing_str = missing_file.to_str().expect("utf8 path");
    let bad_sdl_file = tmp.path().join("bad.graphql");
    fs::write(&bad_sdl_file, "this is not valid graphql {{{").expect("write bad sdl");
    let bad_sdl_str = bad_sdl_file.to_str().expect("utf8 path");

    let cases: &[&[&str]] = &[
        &[],
        &["unknown-subcommand"],
        &[
            "generate",
            schema_str,
            "--target",
            "python",
            "--out-dir",
            untouched_str,
        ],
        &["generate", schema_str, "--out-dir", untouched_str],
        &["generate", schema_str, "--target", "rust"],
        &["generate", "--target", "rust", "--out-dir", untouched_str],
        &[
            "generate",
            missing_str,
            "--target",
            "rust",
            "--out-dir",
            untouched_str,
        ],
        &[
            "generate",
            bad_sdl_str,
            "--target",
            "typescript",
            "--out-dir",
            untouched_str,
        ],
        &[
            "check",
            schema_str,
            "--target",
            "rust",
            "--out-dir",
            untouched_str,
            "--bogus",
        ],
    ];

    for args in cases {
        let out = run_cli(args);
        assert!(!out.status.success(), "expected failure for args {args:?}");
        let events = parse_and_validate_jsonl(&out.stderr);
        assert_eq!(events[0]["event"], "error");
        assert!(
            !untouched_dir.exists(),
            "failed invocation {args:?} must not create --out-dir"
        );
    }
}

#[test]
fn non_empty_dir_tampering_missing_manifest_and_schema_drift_lifecycle() {
    let tmp = TempDir::new().expect("create temp dir");
    let schema_path = tmp.path().join("app.graphql");
    let original_sdl = fs::read_to_string(tool_schema()).expect("read tool.graphql");
    fs::write(&schema_path, &original_sdl).expect("write app.graphql");
    let schema_str = schema_path.to_str().expect("utf8 path");

    for (target, generated_file) in [("rust", "cli.rs"), ("typescript", "cli.parser.ts")] {
        let out_dir = tmp.path().join(format!("out-{target}"));
        fs::create_dir_all(&out_dir).expect("create out_dir");
        let sentinel_path = out_dir.join("README.user.txt");
        fs::write(&sentinel_path, b"do not clobber\n").expect("write sentinel");
        let out_str = out_dir.to_str().expect("utf8 path");

        // 1. Generate into non-empty dir preserves unrelated files.
        let gen_out = run_cli(&[
            "generate",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(
            gen_out.status.success(),
            "generate {target} failed: {}",
            String::from_utf8_lossy(&gen_out.stderr)
        );
        assert_eq!(
            fs::read(&sentinel_path).expect("read sentinel"),
            b"do not clobber\n"
        );

        // 2. Check passes with unrelated file present.
        let chk = run_cli(&[
            "check",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(chk.status.success(), "check {target} should pass");

        // 3. Tamper generated file -> check fails WITHOUT mutating bytes or mtime.
        let gen_file = out_dir.join(generated_file);
        let mut tampered = fs::read(&gen_file).expect("read generated file");
        tampered.extend_from_slice(b"\n// tampered\n");
        fs::write(&gen_file, &tampered).expect("write tampered file");
        let mtime_before = fs::metadata(&gen_file)
            .expect("metadata before")
            .modified()
            .expect("mtime before");

        let chk_tampered = run_cli(&[
            "check",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(
            !chk_tampered.status.success(),
            "check {target} must fail on tampered file"
        );
        let events = parse_and_validate_jsonl(&chk_tampered.stderr);
        assert_eq!(events[0]["event"], "error");
        assert_eq!(
            fs::read(&gen_file).expect("read after check"),
            tampered,
            "check must not mutate tampered file bytes"
        );
        assert_eq!(
            fs::metadata(&gen_file)
                .expect("metadata after")
                .modified()
                .expect("mtime after"),
            mtime_before,
            "check must not mutate tampered file mtime"
        );

        // 4. Restore via generate, then delete cli.provenance.json -> check fails without recreating.
        assert!(
            run_cli(&[
                "generate",
                schema_str,
                "--target",
                target,
                "--out-dir",
                out_str
            ])
            .status
            .success()
        );
        let manifest_path = out_dir.join("cli.provenance.json");
        fs::remove_file(&manifest_path).expect("remove manifest");
        let chk_missing = run_cli(&[
            "check",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(
            !chk_missing.status.success(),
            "check {target} must fail when provenance manifest is missing"
        );
        assert!(
            !manifest_path.exists(),
            "check {target} must not recreate missing manifest"
        );

        // 5. Restore via generate, then edit schema -> check fails, generate refreshes, check passes.
        assert!(
            run_cli(&[
                "generate",
                schema_str,
                "--target",
                target,
                "--out-dir",
                out_str
            ])
            .status
            .success()
        );
        let edited_sdl = format!("{original_sdl}\n# edited comment to change sourceDigest\n");
        fs::write(&schema_path, &edited_sdl).expect("write edited schema");

        let chk_stale = run_cli(&[
            "check",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(
            !chk_stale.status.success(),
            "check {target} must fail after schema edit"
        );
        let regen = run_cli(&[
            "generate",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(regen.status.success(), "regenerate {target} must succeed");
        let chk_fresh = run_cli(&[
            "check",
            schema_str,
            "--target",
            target,
            "--out-dir",
            out_str,
        ]);
        assert!(
            chk_fresh.status.success(),
            "check {target} must pass after regeneration"
        );

        // Restore original schema for the next target iteration.
        fs::write(&schema_path, &original_sdl).expect("restore schema");
    }
}

#[test]
fn equals_flag_syntax_human_mode_and_duplicate_flags() {
    let tmp = TempDir::new().expect("create temp dir");
    let schema = tool_schema();
    let schema_str = schema.to_str().expect("utf8 path");
    let out_dir = tmp.path().join("eq-out");
    let out_arg = format!("--out-dir={}", out_dir.display());

    let gen_out = run_cli(&[
        "generate",
        "--target=typescript",
        &out_arg,
        "--zod",
        schema_str,
        "--human",
    ]);
    assert!(
        gen_out.status.success(),
        "equals-form generate --human failed: {}",
        String::from_utf8_lossy(&gen_out.stderr)
    );
    let stdout = String::from_utf8_lossy(&gen_out.stdout);
    assert!(stdout.contains("generated typescript outputs"));

    let chk_out = run_cli(&[
        "check",
        "--target=typescript",
        &out_arg,
        "--zod",
        schema_str,
        "--humanize",
    ]);
    assert!(
        chk_out.status.success(),
        "equals-form check --humanize failed: {}",
        String::from_utf8_lossy(&chk_out.stderr)
    );
    assert!(String::from_utf8_lossy(&chk_out.stdout).contains("up to date"));

    // Duplicate --target must fail closed, and --human formats stderr as prose.
    let dup = run_cli(&[
        "generate",
        schema_str,
        "--target",
        "rust",
        "--target",
        "rust",
        "--out-dir",
        out_dir.to_str().expect("utf8 path"),
        "--human",
    ]);
    assert!(!dup.status.success());
    let stderr = String::from_utf8_lossy(&dup.stderr);
    assert!(stderr.starts_with("error: duplicate flag `--target`"));
}
