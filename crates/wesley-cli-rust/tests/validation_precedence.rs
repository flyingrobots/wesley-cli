//! Integration tests for RFC 0001 §4.3 Rust validation precedence, exclusive groups,
//! required-field ordering, post-scan default materialization, prelude shadowing, and
//! seeded adversarial argv fuzzing.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly"
)]

use serde_json::Value;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::tempdir;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_rust::emit_parser_module;

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/cli-v1")
        .join(rel)
}

fn corpus_canon(rel: &str) -> CanonV1 {
    let raw = fs::read_to_string(corpus_path(rel)).expect("corpus canon should exist");
    decode_strict_json(&raw).expect("corpus canon should decode strictly")
}

fn corpus_json(rel: &str) -> Value {
    let raw = fs::read_to_string(corpus_path(rel)).expect("corpus json should exist");
    serde_json::from_str(&raw).expect("corpus json should parse")
}

fn compile_and_run_generated(generated: &str, harness_main: &str) {
    let dir = tempdir().expect("temp dir");
    let gen_path = dir.path().join("parser.rs");
    let main_path = dir.path().join("main.rs");
    let bin_path = dir.path().join("harness");

    fs::write(&gen_path, generated).expect("write generated rust");
    fs::write(&main_path, format!("mod parser;\n{harness_main}")).expect("write harness");

    let compile = Command::new("rustc")
        .arg("--edition=2024")
        .arg("-D")
        .arg("warnings")
        .arg(&main_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("run rustc");
    assert!(
        compile.status.success(),
        "rustc failed:\nstdout:\n{}\nstderr:\n{}\ngenerated:\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
        generated
    );

    let run = Command::new(&bin_path).output().expect("run harness");
    assert!(
        run.status.success(),
        "harness failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let (pairs, rem) = hex.as_bytes().as_chunks::<2>();
    assert!(rem.is_empty(), "hex token must have even length: {hex:?}");
    pairs
        .iter()
        .map(|pair| {
            let s = std::str::from_utf8(pair).expect("ASCII hex pair");
            u8::from_str_radix(s, 16).expect("valid hex byte")
        })
        .collect()
}

fn expected_diagnostic_expr(outcome: &Value) -> (String, String) {
    let code = outcome
        .get("code")
        .and_then(Value::as_str)
        .expect("diagnostic code");
    let expr = match code {
        "cli.invalid_token" => {
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!("CliDiagnostic::InvalidToken {{ token_index: {ti} }}")
        }
        "cli.missing_command" => {
            let prefix = outcome
                .get("commandPrefix")
                .and_then(Value::as_str)
                .expect("commandPrefix");
            format!("CliDiagnostic::MissingCommand {{ command_prefix: {prefix:?} }}")
        }
        "cli.unknown_command" => {
            let prefix = outcome
                .get("commandPrefix")
                .and_then(Value::as_str)
                .expect("commandPrefix");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!(
                "CliDiagnostic::UnknownCommand {{ command_prefix: {prefix:?}, token_index: {ti} }}"
            )
        }
        "cli.unexpected_control" => {
            let cmd = match outcome.get("command").and_then(Value::as_str) {
                Some(c) => format!("Some({c:?})"),
                None => "None".to_owned(),
            };
            let prefix = match outcome.get("commandPrefix").and_then(Value::as_str) {
                Some(p) => format!("Some({p:?})"),
                None => "None".to_owned(),
            };
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!(
                "CliDiagnostic::UnexpectedControl {{ command: {cmd}, command_prefix: {prefix}, token_index: {ti} }}"
            )
        }
        "cli.unknown_option" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!("CliDiagnostic::UnknownOption {{ command: {cmd:?}, token_index: {ti} }}")
        }
        "cli.duplicate_option" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let field = outcome.get("field").and_then(Value::as_str).expect("field");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            let first = outcome
                .get("firstTokenIndex")
                .and_then(Value::as_u64)
                .expect("firstTokenIndex");
            format!(
                "CliDiagnostic::DuplicateOption {{ command: {cmd:?}, field: {field:?}, token_index: {ti}, first_token_index: {first} }}"
            )
        }
        "cli.missing_value" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let field = outcome.get("field").and_then(Value::as_str).expect("field");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!(
                "CliDiagnostic::MissingValue {{ command: {cmd:?}, field: {field:?}, token_index: {ti} }}"
            )
        }
        "cli.unexpected_value" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let field = outcome.get("field").and_then(Value::as_str).expect("field");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!(
                "CliDiagnostic::UnexpectedValue {{ command: {cmd:?}, field: {field:?}, token_index: {ti} }}"
            )
        }
        "cli.invalid_type" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let field = outcome.get("field").and_then(Value::as_str).expect("field");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            let expected = outcome
                .get("expectedType")
                .and_then(Value::as_str)
                .expect("expectedType");
            format!(
                "CliDiagnostic::InvalidType {{ command: {cmd:?}, field: {field:?}, token_index: {ti}, expected_type: {expected:?} }}"
            )
        }
        "cli.unexpected_positional" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!("CliDiagnostic::UnexpectedPositional {{ command: {cmd:?}, token_index: {ti} }}")
        }
        "cli.mutually_exclusive" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let group = outcome.get("group").and_then(Value::as_str).expect("group");
            let fields: Vec<String> = outcome
                .get("fields")
                .and_then(Value::as_array)
                .expect("fields")
                .iter()
                .map(|v| format!("{:?}", v.as_str().expect("field str")))
                .collect();
            let ti = outcome
                .get("tokenIndex")
                .and_then(Value::as_u64)
                .expect("tokenIndex");
            format!(
                "CliDiagnostic::MutuallyExclusive {{ command: {cmd:?}, group: {group:?}, fields: vec![{}], token_index: {ti} }}",
                fields.join(", ")
            )
        }
        "cli.missing_required" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .expect("command");
            let field = outcome.get("field").and_then(Value::as_str).expect("field");
            format!("CliDiagnostic::MissingRequired {{ command: {cmd:?}, field: {field:?} }}")
        }
        other => panic!("unexpected diagnostic code in corpus: {other}"),
    };
    (code.to_owned(), expr)
}

fn append_diagnostic_vector_checks(
    checks: &mut String,
    cases: &[Value],
    expected_count: usize,
    raw_leak_tokens: &[(&str, &[&str])],
) {
    let mut witness_count = 0usize;
    for case in cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        let outcome = case.get("outcome").expect("case outcome");
        if outcome.get("kind").and_then(Value::as_str) != Some("diagnostic") {
            continue;
        }
        witness_count += 1;

        let (code, diag_expr) = expected_diagnostic_expr(outcome);
        let usage_node = if let Some(cmd) = outcome.get("command").and_then(Value::as_str) {
            format!("Some({cmd:?})")
        } else if let Some(prefix) = outcome.get("commandPrefix").and_then(Value::as_str) {
            if prefix.is_empty() {
                "None".to_owned()
            } else {
                format!("Some({prefix:?})")
            }
        } else {
            "None".to_owned()
        };
        if let Some(hex_tokens) = case.get("argvHexTokens").and_then(Value::as_array) {
            let byte_vecs: Vec<Vec<u8>> = hex_tokens
                .iter()
                .map(|v| decode_hex_bytes(v.as_str().expect("hex string")))
                .collect();
            let all_utf8 = byte_vecs.iter().all(|b| std::str::from_utf8(b).is_ok());

            if all_utf8 {
                let rendered: Vec<String> = byte_vecs
                    .iter()
                    .map(|b| format!("{:?}", std::str::from_utf8(b).expect("utf8")))
                    .collect();
                let _ = writeln!(
                    checks,
                    "    let err = parse_cli(&s(&[{}])).expect_err(\"case {id}\");",
                    rendered.join(", ")
                );
                let _ = writeln!(
                    checks,
                    "    assert_eq!(err.diagnostic, {diag_expr}, \"case {id} diagnostic\");"
                );
                let _ = writeln!(
                    checks,
                    "    assert_eq!(err.diagnostic.code(), {code:?}, \"case {id} code\");"
                );
                let _ = writeln!(
                    checks,
                    "    assert!(!err.message.contains('\\0'), \"case {id} NUL leak in message\");"
                );
                let _ = writeln!(
                    checks,
                    "    assert!(!err.usage.contains('\\0'), \"case {id} NUL leak in usage\");"
                );
            } else {
                let rendered_vecs: Vec<String> = byte_vecs
                    .iter()
                    .map(|b| format!("OsString::from_vec(vec!{b:?})"))
                    .collect();
                let _ = writeln!(checks, "    #[cfg(unix)]");
                let _ = writeln!(checks, "    {{");
                let _ = writeln!(
                    checks,
                    "        use std::os::unix::ffi::OsStringExt;\n        let argv = vec![{}];",
                    rendered_vecs.join(", ")
                );
                let _ = writeln!(
                    checks,
                    "        let err = parse_cli_os(&argv).expect_err(\"case {id}\");"
                );
                let _ = writeln!(
                    checks,
                    "        assert_eq!(err.diagnostic, {diag_expr}, \"case {id} diagnostic\");"
                );
                let _ = writeln!(
                    checks,
                    "        assert_eq!(err.diagnostic.code(), {code:?}, \"case {id} code\");"
                );
                let _ = writeln!(checks, "    }}");
            }
            continue;
        }

        let argv: Vec<String> = case
            .get("argv")
            .and_then(Value::as_array)
            .expect("argv array")
            .iter()
            .map(|v| format!("{:?}", v.as_str().expect("argv str")))
            .collect();
        let _ = writeln!(
            checks,
            "    let err = parse_cli(&s(&[{}])).expect_err(\"case {id}\");",
            argv.join(", ")
        );
        let _ = writeln!(
            checks,
            "    assert_eq!(err.diagnostic, {diag_expr}, \"case {id} diagnostic\");"
        );
        let _ = writeln!(
            checks,
            "    assert_eq!(err.diagnostic.code(), {code:?}, \"case {id} code\");"
        );
        if let Some((_, forbidden)) = raw_leak_tokens.iter().find(|(cid, _)| *cid == id) {
            for raw in *forbidden {
                let _ = writeln!(
                    checks,
                    "    assert!(!err.message.contains({raw:?}), \"case {id} leaked raw token in message: {{}}\", err.message);"
                );
                let _ = writeln!(
                    checks,
                    "    assert_eq!(err.usage, render_usage({usage_node}), \"case {id} usage must be static render_usage\");"
                );
            }
        }
    }
    assert_eq!(
        witness_count, expected_count,
        "expected {expected_count} diagnostic vectors"
    );
}

#[test]
fn qw_all_23_diagnostic_vectors_match_exact_codes_coordinates_and_leak_no_raw_tokens() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_parser_module(&canon).expect("qw parser module should emit");

    // Oracle: corpus/cli-v1/argv/qw-argv.json (all 23 diagnostic vectors) + RFC 0001 §4.3.
    let vectors = corpus_json("argv/qw-argv.json");
    let cases = vectors
        .get("cases")
        .and_then(Value::as_array)
        .expect("qw-argv.json cases");

    let forbidden: &[(&str, &[&str])] = &[
        ("qw-unknown-root-command", &["unknown"]),
        (
            "qw-install-unexpected-value-on-switch",
            &["--quiet=false", "false"],
        ),
        ("qw-install-unknown-no-negation", &["--no-quiet"]),
        (
            "qw-install-unknown-option-equals",
            &["--bogus=1", "--bogus"],
        ),
        ("qw-install-unexpected-positional", &["first", "second"]),
        (
            "qw-install-mutually-exclusive-manifest-source",
            &["--manifest=x"],
        ),
        ("qw-warpspace-dotted-unknown-command", &["warpspace.verify"]),
        ("qw-warpspace-verify-invalid-enum-separate", &["SLOW"]),
        (
            "qw-warpspace-verify-invalid-enum-equals",
            &["--mode=SLOW", "SLOW"],
        ),
        (
            "qw-warpspace-verify-precedence-unknown-before-missing-required",
            &["--bogus"],
        ),
    ];

    let mut checks = String::from(
        r#"
use std::ffi::OsString;
use parser::{CliDiagnostic, parse_cli, parse_cli_os, render_usage};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    let _ = OsString::new();
"#,
    );
    append_diagnostic_vector_checks(&mut checks, cases, 23, forbidden);
    checks.push_str("}\n");
    compile_and_run_generated(&source, &checks);
}

#[test]
fn numeric_and_list_all_7_diagnostic_vectors_match_exact_codes_coordinates_and_leak_no_raw_tokens()
{
    let canon = corpus_canon("canon/positive/numeric-and-list.canon.json");
    let source = emit_parser_module(&canon).expect("numeric-and-list parser module should emit");

    // Oracle: corpus/cli-v1/argv/numeric-and-list-argv.json (all 7 diagnostic vectors) + RFC 0001 §4.3.
    let vectors = corpus_json("argv/numeric-and-list-argv.json");
    let cases = vectors
        .get("cases")
        .and_then(Value::as_array)
        .expect("numeric-and-list-argv.json cases");

    let forbidden: &[(&str, &[&str])] = &[
        ("num-reject-leading-zero", &["01"]),
        ("num-reject-negative-zero", &["-0"]),
        ("num-reject-int32-overflow", &["2147483648"]),
        ("num-reject-int32-underflow", &["-2147483649"]),
        ("num-reject-plus-sign", &["+1"]),
        ("num-reject-decimal", &["1.5"]),
        ("num-reject-exponent", &["1e2"]),
    ];

    let mut checks = String::from(
        r#"
use parser::{CliDiagnostic, parse_cli, render_usage};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
"#,
    );
    append_diagnostic_vector_checks(&mut checks, cases, 7, forbidden);
    checks.push_str("}\n");
    compile_and_run_generated(&source, &checks);
}

#[test]
fn raw_token_canary_never_leaks_into_message_or_usage_across_diagnostics() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_parser_module(&canon).expect("qw parser module should emit");

    // Oracle: RFC 0001 §4.3 — structured errors and diagnostic messages must never echo raw argv text.
    let harness = r#"
use parser::parse_cli;

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    const CANARY: &str = "CANARY_RAW_SECRET_99173";
    let cases: &[(&str, Vec<String>)] = &[
        ("invalid_token", s(&["install", "CANARY_RAW_SECRET_99173\0"])),
        ("unknown_command", s(&[CANARY])),
        ("unknown_option", s(&["install", "--CANARY_RAW_SECRET_99173"])),
        ("unknown_option_eq", s(&["install", "--CANARY_RAW_SECRET_99173=val"])),
        ("unexpected_value", s(&["install", "--quiet=CANARY_RAW_SECRET_99173"])),
        ("invalid_type_sep", s(&["warpspace", "verify", "--mode", CANARY, "r1"])),
        ("invalid_type_eq", s(&["warpspace", "verify", "--mode=CANARY_RAW_SECRET_99173", "r1"])),
        ("unexpected_positional", s(&["install", "first", CANARY])),
        ("missing_value_before_opt", s(&["install", "--root", "--CANARY_RAW_SECRET_99173"])),
        ("duplicate_value_flag", s(&["install", "--root", CANARY, "--root=other"])),
        ("mutually_exclusive", s(&["install", CANARY, "--manifest=CANARY_RAW_SECRET_99173"])),
    ];

    for (label, argv) in cases {
        let err = parse_cli(argv).expect_err(label);
        assert!(
            !err.message.contains(CANARY),
            "{label}: raw canary leaked into err.message: {}",
            err.message
        );
        assert!(
            !err.usage.contains(CANARY),
            "{label}: raw canary leaked into err.usage"
        );
    }
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn multi_fault_precedence_aliases_three_way_exclusive_required_order_and_optional_switch() {
    // Oracle: RFC 0001 §3.3 & §4.3 — duplicate across short/long aliases, 3-way exclusive groups
    // ordered by first occurrence with second member's token_index, ascending ASCII group-name
    // tie-break, exclusive before missing_required, positionals by index before required flags
    // by ascending ASCII long name, post-check default materialization, and optional boolean switch.
    let canon_json = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": { "name": "deployctl", "version": "1.0.0", "intent": "Deploy service" },
  "commands": [
    {
      "id": "deploy",
      "path": ["deploy"],
      "argsType": "DeployArgs",
      "intent": "Run deployment",
      "idempotent": false,
      "network": true,
      "positionals": [
        { "index": 0, "rest": false, "name": "firstPos", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": true } },
        { "index": 1, "rest": false, "name": "secondPos", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": true } }
      ],
      "flags": [
        { "long": "--a1", "name": "a1", "type": { "kind": "SCALAR", "name": "Boolean", "list": false, "required": false } },
        { "long": "--a2", "name": "a2", "type": { "kind": "SCALAR", "name": "Boolean", "list": false, "required": false } },
        { "long": "--alpha", "name": "alpha", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": true } },
        { "long": "--from-file", "name": "fromFile", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": false } },
        { "long": "--from-git", "name": "fromGit", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": false } },
        { "long": "--from-url", "name": "fromUrl", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": false } },
        { "long": "--mode", "name": "mode", "type": { "kind": "ENUM", "name": "DeployMode", "list": false, "required": true }, "default": "FAST" },
        { "long": "--verbose", "short": "-v", "name": "verbose", "type": { "kind": "SCALAR", "name": "Boolean", "list": false, "required": false } },
        { "long": "--zeta", "name": "zeta", "type": { "kind": "SCALAR", "name": "String", "list": false, "required": true } }
      ],
      "exclusiveGroups": [
        { "group": "alphaGroup", "members": ["a1", "a2"] },
        { "group": "source", "members": ["fromFile", "fromGit", "fromUrl"] }
      ],
      "emits": []
    }
  ],
  "results": [],
  "types": [
    {
      "kind": "ENUM",
      "name": "DeployMode",
      "values": [{ "name": "FAST" }, { "name": "SAFE" }]
    }
  ]
}"#;
    let canon = decode_strict_json(canon_json).expect("custom precedence canon should decode");
    let source = emit_parser_module(&canon).expect("custom precedence parser should emit");

    let harness = r#"
use parser::{CliAction, CliArgs, CliDiagnostic, DeployArgs, DeployMode, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    // 1. Duplicate across short/long alias in both directions.
    let err_sl = parse_cli(&s(&["deploy", "-v", "--verbose"])).expect_err("dup -v --verbose");
    assert_eq!(
        err_sl.diagnostic,
        CliDiagnostic::DuplicateOption {
            command: "deploy",
            field: "verbose",
            token_index: 2,
            first_token_index: 1,
        }
    );
    let err_ls = parse_cli(&s(&["deploy", "--verbose", "-v"])).expect_err("dup --verbose -v");
    assert_eq!(
        err_ls.diagnostic,
        CliDiagnostic::DuplicateOption {
            command: "deploy",
            field: "verbose",
            token_index: 2,
            first_token_index: 1,
        }
    );

    // 2. 3-way exclusive group reports all supplied members in first-occurrence order
    //    and token_index of the second distinct supplied member, winning over missing required fields.
    let err_3way = parse_cli(&s(&[
        "deploy",
        "--from-url", "u",
        "--from-file", "f",
        "--from-git", "g",
    ]))
    .expect_err("3-way exclusive conflict");
    assert_eq!(
        err_3way.diagnostic,
        CliDiagnostic::MutuallyExclusive {
            command: "deploy",
            group: "source",
            fields: vec!["fromUrl", "fromFile", "fromGit"],
            token_index: 3,
        }
    );
    assert_eq!(err_3way.diagnostic.code(), "cli.mutually_exclusive");

    // 3. Multiple exclusive group conflicts: ascending ASCII group name (`alphaGroup` < `source`) wins.
    let err_multi_grp = parse_cli(&s(&[
        "deploy",
        "--from-file", "f",
        "--from-git", "g",
        "--a2",
        "--a1",
    ]))
    .expect_err("multiple exclusive conflicts");
    assert_eq!(
        err_multi_grp.diagnostic,
        CliDiagnostic::MutuallyExclusive {
            command: "deploy",
            group: "alphaGroup",
            fields: vec!["a2", "a1"],
            token_index: 6,
        }
    );

    // 4. Multiple missing required fields: positionals by ascending index first,
    //    then required flags without defaults by ascending ASCII long name.
    let err_pos0 = parse_cli(&s(&["deploy"])).expect_err("missing firstPos");
    assert_eq!(
        err_pos0.diagnostic,
        CliDiagnostic::MissingRequired { command: "deploy", field: "firstPos" }
    );
    let err_pos1 = parse_cli(&s(&["deploy", "p0"])).expect_err("missing secondPos");
    assert_eq!(
        err_pos1.diagnostic,
        CliDiagnostic::MissingRequired { command: "deploy", field: "secondPos" }
    );
    let err_alpha = parse_cli(&s(&["deploy", "p0", "p1"])).expect_err("missing --alpha before --zeta");
    assert_eq!(
        err_alpha.diagnostic,
        CliDiagnostic::MissingRequired { command: "deploy", field: "alpha" }
    );
    let err_zeta = parse_cli(&s(&["deploy", "p0", "p1", "--alpha", "a"])).expect_err("missing --zeta");
    assert_eq!(
        err_zeta.diagnostic,
        CliDiagnostic::MissingRequired { command: "deploy", field: "zeta" }
    );

    // 5. Post-scan default materialization (--mode defaults to DeployMode::Fast after all checks pass)
    //    and optional boolean switch absent (None) vs present (Some(true)).
    let ok_absent_switch = parse_cli(&s(&[
        "deploy", "p0", "p1", "--alpha", "a", "--zeta", "z",
    ]))
    .expect("valid invocation with optional switch absent");
    assert_eq!(
        ok_absent_switch,
        CliAction::Command(CliArgs::Deploy(DeployArgs {
            second_pos: String::from("p1"),
            first_pos: String::from("p0"),
            zeta: String::from("z"),
            alpha: String::from("a"),
            verbose: None,
            from_file: None,
            from_git: None,
            from_url: None,
            a1: None,
            a2: None,
            mode: DeployMode::Fast,
        }))
    );

    let ok_present_switch = parse_cli(&s(&[
        "deploy", "p0", "p1", "--alpha", "a", "--zeta", "z", "-v",
    ]))
    .expect("valid invocation with optional switch supplied");
    match ok_present_switch {
        CliAction::Command(CliArgs::Deploy(args)) => assert_eq!(args.verbose, Some(true)),
        other => panic!("unexpected action: {other:?}"),
    }
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn enum_named_vec_compiles_without_prelude_shadowing_and_parses_cleanly() {
    // Oracle: PR #64 Finding 2 — user-defined enum named `Vec` must not shadow `::std::vec::Vec`
    // in generated parser code, exclusive-group checks, or list fields.
    let canon_json = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": { "name": "vectool", "version": "1.0.0", "intent": "Shadow prelude Vec" },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run with enum Vec",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [
        { "long": "--alt", "name": "alt", "type": { "kind": "SCALAR", "name": "Boolean", "list": false, "required": false } },
        { "long": "--dir", "name": "dir", "type": { "kind": "ENUM", "name": "Vec", "list": false, "required": false } },
        { "long": "--dirs", "name": "dirs", "type": { "kind": "ENUM", "name": "Vec", "list": true, "required": false } }
      ],
      "exclusiveGroups": [
        { "group": "direction", "members": ["alt", "dir"] }
      ],
      "emits": []
    }
  ],
  "results": [],
  "types": [
    {
      "kind": "ENUM",
      "name": "Vec",
      "values": [{ "name": "NORTH" }, { "name": "SOUTH" }]
    }
  ]
}"#;
    let canon = decode_strict_json(canon_json).expect("enum Vec canon should decode");
    let source = emit_parser_module(&canon).expect("enum Vec parser should emit");

    let harness = r#"
use parser::{CliAction, CliArgs, CliDiagnostic, RunArgs, Vec as DirVec, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    let ok = parse_cli(&s(&["run", "--dirs", "NORTH", "--dirs=SOUTH"])).expect("parse with Vec enum");
    assert_eq!(
        ok,
        CliAction::Command(CliArgs::Run(RunArgs {
            dir: None,
            dirs: Some(vec![DirVec::North, DirVec::South]),
            alt: None,
        }))
    );

    let excl = parse_cli(&s(&["run", "--dir", "SOUTH", "--alt"])).expect_err("exclusive with Vec enum");
    assert_eq!(
        excl.diagnostic,
        CliDiagnostic::MutuallyExclusive {
            command: "run",
            group: "direction",
            fields: vec!["dir", "alt"],
            token_index: 3,
        }
    );
}
"#;
    compile_and_run_generated(&source, harness);
}

fn run_seeded_fuzz_on_canon(
    canon_rel: &str,
    seed: u64,
    bias_roots: &[&str],
    extra_tokens: &[&str],
) {
    let canon = corpus_canon(canon_rel);
    let source = emit_parser_module(&canon).expect("fuzz target parser should emit");

    let roots_lit: Vec<String> = bias_roots.iter().map(|r| format!("{r:?}")).collect();
    let extra_lit: Vec<String> = extra_tokens.iter().map(|t| format!("{t:?}")).collect();

    let harness = format!(
        r#"
use parser::parse_cli;

struct XorShift64(u64);

impl XorShift64 {{
    fn next_u64(&mut self) -> u64 {{
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }}

    fn next_usize(&mut self, bound: usize) -> usize {{
        (self.next_u64() as usize) % bound
    }}
}}

fn main() {{
    const SEED: u64 = {seed}_u64;
    const CASES: usize = 500;
    const ROOTS: &[&str] = &[{roots}];
    const BASE: &[&str] = &[
        "unknown", "", "-", "--", "---", "-h", "--help", "--version",
        "-ab", "-qq", "--bogus", "--bogus=1", "=", "--=", "-=",
        "\0", "install\0", "--root\0a", "0", "-0", "-1", "-42", "01", "+1",
        "2147483647", "2147483648", "-2147483648", "-2147483649",
        "999999999999999999999999999", "__proto__", "constructor",
        "🔥", "日本語", "\n\r\t", "   ",
    ];
    const EXTRA: &[&str] = &[{extra}];

    let mut alphabet: Vec<&str> = Vec::with_capacity(BASE.len() + EXTRA.len() + ROOTS.len());
    alphabet.extend_from_slice(ROOTS);
    alphabet.extend_from_slice(EXTRA);
    alphabet.extend_from_slice(BASE);

    let mut rng = XorShift64(SEED);
    let mut ok_count = 0usize;
    let mut err_count = 0usize;

    for case_idx in 0..CASES {{
        let len = rng.next_usize(20);
        let mut argv = Vec::with_capacity(len);
        if len > 0 && case_idx % 2 == 0 {{
            for seg in ROOTS[case_idx % ROOTS.len()].split(' ') {{
                if argv.len() < len {{
                    argv.push(String::from(seg));
                }}
            }}
        }}
        while argv.len() < len {{
            let tok = alphabet[rng.next_usize(alphabet.len())];
            argv.push(String::from(tok));
        }}

        match parse_cli(&argv) {{
            Ok(_) => ok_count += 1,
            Err(err) => {{
                err_count += 1;
                let code = err.diagnostic.code();
                assert!(
                    code.starts_with("cli."),
                    "seed={{SEED:#x}} case={{case_idx}} argv={{argv:?}}: invalid code {{code:?}}"
                );
                assert!(
                    !err.message.is_empty(),
                    "seed={{SEED:#x}} case={{case_idx}} argv={{argv:?}}: empty message"
                );
                assert!(
                    !err.usage.is_empty(),
                    "seed={{SEED:#x}} case={{case_idx}} argv={{argv:?}}: empty usage"
                );
            }}
        }}
    }}

    assert!(ok_count > 0, "seed={{SEED:#x}}: fuzz corpus produced zero Ok outcomes");
    assert!(err_count > 0, "seed={{SEED:#x}}: fuzz corpus produced zero Err outcomes");
}}
"#,
        roots = roots_lit.join(", "),
        extra = extra_lit.join(", "),
    );
    compile_and_run_generated(&source, &harness);
}

#[test]
fn seeded_adversarial_argv_fuzzing_never_panics_across_500_sequences() {
    // Oracle: RFC 0001 §4 — parse_cli is total over all finite UTF-8 token slices and never panics.
    run_seeded_fuzz_on_canon(
        "canon/positive/qw.canon.json",
        0x5EED_CAFE_0036_BEEF,
        &["install", "warpspace verify"],
        &[
            "-q",
            "--quiet",
            "--quiet=false",
            "--root",
            "--root=",
            "--root=-x",
            "--root=--help",
            "--lock",
            "--manifest",
            "--manifest=x",
            "--allow-dirty",
            "--skip-sync",
            "--mode",
            "--mode=FAST",
            "--mode=FULL",
            "--mode=SLOW",
            "FAST",
            "FULL",
        ],
    );
    run_seeded_fuzz_on_canon(
        "canon/positive/numeric-and-list.canon.json",
        0x5EED_CAFE_0036_C0DE,
        &["calc"],
        &[
            "--max",
            "--min",
            "--tag",
            "-t",
            "--max=-5",
            "--min=0",
            "--tag=a=b=c",
            "--tag=",
        ],
    );
}
