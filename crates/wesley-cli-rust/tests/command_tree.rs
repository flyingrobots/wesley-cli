//! Integration tests for Rust command-tree resolution, control actions, and usage rendering.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly"
)]

use serde_json::Value;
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

#[test]
fn qw_usage_renderer_matches_all_corpus_usage_facts_and_invariants() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source_a = emit_parser_module(&canon).expect("qw parser module should emit");
    let source_b =
        emit_parser_module(&canon).expect("qw parser module should emit deterministically");
    assert_eq!(
        source_a, source_b,
        "parser module emission must be deterministic"
    );

    // Verify against corpus/cli-v1/usage/qw-usage.json oracle.
    let usage_facts = corpus_json("usage/qw-usage.json");
    let nodes = usage_facts
        .get("nodes")
        .and_then(Value::as_array)
        .expect("qw-usage.json nodes array");
    assert_eq!(nodes.len(), 4, "qw-usage.json should have 4 usage nodes");

    let mut checks = String::from(
        r#"
use parser::render_usage;

fn main() {
    let root = render_usage(None);
    assert!(!root.is_empty(), "root usage must not be empty");
    assert_eq!(render_usage(Some("")), root, "empty string must map to root usage");
    assert_eq!(render_usage(Some("unknown")), root, "unknown id must fall back to root usage");
    assert_eq!(render_usage(Some("__proto__")), root, "hostile id must fall back to root usage");
    assert_eq!(render_usage(Some("warpspace.unknown")), root, "unknown nested id must fall back to root usage");
"#,
    );

    for node in nodes {
        let id = node.get("id").and_then(Value::as_str).expect("node id");
        let intent = node
            .get("intent")
            .and_then(Value::as_str)
            .expect("node intent");
        let arg = if id.is_empty() {
            "None".to_owned()
        } else {
            format!("Some({id:?})")
        };
        checks.push_str(&format!(
            "    {{\n        let text = render_usage({arg});\n\
             \x20       assert!(!text.is_empty(), \"usage for '{id}' must not be empty\");\n\
             \x20       assert!(!text.contains('\\r'), \"usage for '{id}' must use LF line endings\");\n\
             \x20       assert!(!text.contains('\\x1b'), \"usage for '{id}' must not contain ANSI escapes\");\n\
             \x20       assert!(text.contains({intent:?}), \"usage for '{id}' must include intent\");\n"
        ));
        if let Some(desc) = node.get("description").and_then(Value::as_str) {
            checks.push_str(&format!(
                "        assert!(text.contains({desc:?}), \"usage for '{id}' must include description\");\n"
            ));
        }
        if let Some(subs) = node.get("subcommands").and_then(Value::as_array) {
            for sub in subs {
                let s = sub.as_str().expect("subcommand string");
                checks.push_str(&format!(
                    "        assert!(text.contains({s:?}), \"usage for '{id}' must include subcommand {s}\");\n"
                ));
            }
        }
        if let Some(positionals) = node.get("positionals").and_then(Value::as_array) {
            for pos in positionals {
                let name = pos
                    .get("name")
                    .and_then(Value::as_str)
                    .expect("positional name");
                checks.push_str(&format!(
                    "        assert!(text.contains({name:?}), \"usage for '{id}' must include positional {name}\");\n"
                ));
            }
        }
        if let Some(flags) = node.get("flags").and_then(Value::as_array) {
            for flag in flags {
                let long = flag.get("long").and_then(Value::as_str).expect("flag long");
                checks.push_str(&format!(
                    "        assert!(text.contains({long:?}), \"usage for '{id}' must include flag {long}\");\n"
                ));
                if let Some(short) = flag.get("short").and_then(Value::as_str) {
                    checks.push_str(&format!(
                        "        assert!(text.contains({short:?}), \"usage for '{id}' must include short {short}\");\n"
                    ));
                }
            }
        }
        if let Some(groups) = node.get("exclusiveGroups").and_then(Value::as_array) {
            for grp in groups {
                let gname = grp
                    .get("group")
                    .and_then(Value::as_str)
                    .expect("group name");
                checks.push_str(&format!(
                    "        assert!(text.contains({gname:?}), \"usage for '{id}' must include exclusive group {gname}\");\n"
                ));
                if let Some(members) = grp.get("members").and_then(Value::as_array) {
                    for member in members {
                        let m = member.as_str().expect("member string");
                        checks.push_str(&format!(
                            "        assert!(text.contains({m:?}), \"usage for '{id}' must include group member {m}\");\n"
                        ));
                    }
                }
            }
        }
        checks.push_str("    }\n");
    }

    checks.push_str("}\n");
    compile_and_run_generated(&source_a, &checks);
}

#[test]
fn qw_command_tree_controls_and_resolution_match_corpus_argv_vectors() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_parser_module(&canon).expect("qw parser module should emit");

    // Oracle: corpus/cli-v1/argv/qw-argv.json (all control, invalid_token,
    // missing_command, unknown_command, and unexpected_control cases).
    let vectors = corpus_json("argv/qw-argv.json");
    let cases = vectors
        .get("cases")
        .and_then(Value::as_array)
        .expect("qw-argv.json cases");

    let mut matched_corpus_cases = 0usize;
    let mut checks = String::from(
        r#"
use parser::{CliAction, CliDiagnostic, ResolvedEntry, parse_cli, render_usage, resolve_entry};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
"#,
    );

    for case in cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        let outcome = case.get("outcome").expect("case outcome");
        let kind = outcome
            .get("kind")
            .and_then(Value::as_str)
            .expect("outcome kind");

        let should_include = match kind {
            "control" => true,
            "diagnostic" => matches!(
                outcome.get("code").and_then(Value::as_str),
                Some(
                    "cli.invalid_token"
                        | "cli.missing_command"
                        | "cli.unknown_command"
                        | "cli.unexpected_control"
                )
            ),
            _ => false,
        };
        if !should_include {
            continue;
        }

        // Skip bad-utf8 hex vector here; it is tested separately via parse_cli_os on Unix.
        if id == "qw-invalid-token-bad-utf8" {
            matched_corpus_cases += 1;
            continue;
        }

        matched_corpus_cases += 1;

        let argv_expr = if let Some(hex_tokens) =
            case.get("argvHexTokens").and_then(Value::as_array)
            && !hex_tokens.is_empty()
        {
            let mut toks = Vec::new();
            for h in hex_tokens {
                let hs = h.as_str().expect("hex string");
                if hs == "00" {
                    toks.push("a\0b".to_owned());
                } else {
                    let bytes: Vec<u8> = hs
                        .as_bytes()
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| {
                            let s = std::str::from_utf8(pair).expect("ascii hex");
                            u8::from_str_radix(s, 16).expect("valid hex")
                        })
                        .collect();
                    toks.push(String::from_utf8(bytes).expect("utf8 hex token"));
                }
            }
            let rendered: Vec<String> = toks.iter().map(|t| format!("{t:?}")).collect();
            format!("s(&[{}])", rendered.join(", "))
        } else {
            let argv = case
                .get("argv")
                .and_then(Value::as_array)
                .expect("argv array");
            let rendered: Vec<String> = argv
                .iter()
                .map(|v| format!("{:?}", v.as_str().expect("argv string")))
                .collect();
            format!("s(&[{}])", rendered.join(", "))
        };

        if kind == "control" {
            let action = outcome
                .get("action")
                .and_then(Value::as_str)
                .expect("control action");
            if action == "help" {
                let node = outcome
                    .get("node")
                    .and_then(Value::as_str)
                    .expect("help node");
                let expected_cmd = if node.is_empty() {
                    "None".to_owned()
                } else {
                    format!("Some({node:?})")
                };
                checks.push_str(&format!(
                    "    {{\n\
                     \x20       let res = parse_cli(&{argv_expr});\n\
                     \x20       assert_eq!(res, Ok(CliAction::Help {{ command: {expected_cmd}, text: render_usage({expected_cmd}) }}), \"case {id}\");\n\
                     \x20   }}\n"
                ));
            } else if action == "version" {
                let ver = outcome
                    .get("version")
                    .and_then(Value::as_str)
                    .expect("version");
                checks.push_str(&format!(
                    "    {{\n\
                     \x20       let res = parse_cli(&{argv_expr});\n\
                     \x20       assert_eq!(res, Ok(CliAction::Version {{ version: {ver:?} }}), \"case {id}\");\n\
                     \x20   }}\n"
                ));
            } else {
                panic!("unexpected control action {action}");
            }
        } else {
            let code = outcome
                .get("code")
                .and_then(Value::as_str)
                .expect("diag code");
            let expected_diag = match code {
                "cli.invalid_token" => {
                    let ti = outcome
                        .get("tokenIndex")
                        .and_then(Value::as_u64)
                        .expect("tokenIndex");
                    format!("CliDiagnostic::InvalidToken {{ token_index: {ti} }}")
                }
                "cli.missing_command" => {
                    let cp = outcome
                        .get("commandPrefix")
                        .and_then(Value::as_str)
                        .expect("commandPrefix");
                    format!("CliDiagnostic::MissingCommand {{ command_prefix: {cp:?} }}")
                }
                "cli.unknown_command" => {
                    let cp = outcome
                        .get("commandPrefix")
                        .and_then(Value::as_str)
                        .expect("commandPrefix");
                    let ti = outcome
                        .get("tokenIndex")
                        .and_then(Value::as_u64)
                        .expect("tokenIndex");
                    format!(
                        "CliDiagnostic::UnknownCommand {{ command_prefix: {cp:?}, token_index: {ti} }}"
                    )
                }
                "cli.unexpected_control" => {
                    let cmd = outcome.get("command").and_then(Value::as_str);
                    let cp = outcome.get("commandPrefix").and_then(Value::as_str);
                    let ti = outcome
                        .get("tokenIndex")
                        .and_then(Value::as_u64)
                        .expect("tokenIndex");
                    let cmd_expr =
                        cmd.map_or_else(|| "None".to_owned(), |c| format!("Some({c:?})"));
                    let cp_expr = cp.map_or_else(|| "None".to_owned(), |c| format!("Some({c:?})"));
                    format!(
                        "CliDiagnostic::UnexpectedControl {{ command: {cmd_expr}, command_prefix: {cp_expr}, token_index: {ti} }}"
                    )
                }
                other => panic!("unexpected diagnostic code {other}"),
            };
            checks.push_str(&format!(
                "    {{\n\
                 \x20       let err = parse_cli(&{argv_expr}).expect_err(\"case {id} must fail\");\n\
                 \x20       assert_eq!(err.diagnostic, {expected_diag}, \"case {id}\");\n\
                 \x20       assert!(!err.message.is_empty(), \"case {id} message\");\n\
                 \x20       assert!(!err.usage.is_empty(), \"case {id} usage\");\n\
                 \x20   }}\n"
            ));
        }
    }

    assert_eq!(
        matched_corpus_cases, 15,
        "expected 15 control/command-tree/invalid-token cases in qw-argv.json"
    );

    // Additional contract checks beyond qw-argv.json:
    checks.push_str(
        r#"
    // Root mixed controls -> UnexpectedControl with command_prefix: Some(""), token_index: 0.
    for mixed in [
        s(&["--help", "install"]),
        s(&["-h", "install"]),
        s(&["--version", "install"]),
    ] {
        let err = parse_cli(&mixed).expect_err("root mixed control must fail");
        assert_eq!(
            err.diagnostic,
            CliDiagnostic::UnexpectedControl {
                command: None,
                command_prefix: Some(""),
                token_index: 0,
            }
        );
        assert_eq!(err.usage, render_usage(None));
    }

    // Branch unknown subcommand and branch --version.
    let branch_unknown = parse_cli(&s(&["warpspace", "SECRET_RAW_TOKEN_999"])).expect_err("unknown branch subcommand");
    assert_eq!(
        branch_unknown.diagnostic,
        CliDiagnostic::UnknownCommand {
            command_prefix: "warpspace",
            token_index: 1,
        }
    );
    assert_eq!(branch_unknown.usage, render_usage(Some("warpspace")));
    assert!(!branch_unknown.message.contains("SECRET_RAW_TOKEN_999"), "must not leak raw token");
    assert!(!branch_unknown.usage.contains("SECRET_RAW_TOKEN_999"), "usage must not leak raw token");

    let branch_ver = parse_cli(&s(&["warpspace", "--version"])).expect_err("branch --version");
    assert_eq!(
        branch_ver.diagnostic,
        CliDiagnostic::UnexpectedControl {
            command: None,
            command_prefix: Some("warpspace"),
            token_index: 1,
        }
    );
    assert_eq!(branch_ver.usage, render_usage(Some("warpspace")));

    // Leaf --version is unexpected control.
    let leaf_ver = parse_cli(&s(&["install", "--version"])).expect_err("leaf --version");
    assert_eq!(
        leaf_ver.diagnostic,
        CliDiagnostic::UnexpectedControl {
            command: Some("install"),
            command_prefix: None,
            token_index: 1,
        }
    );
    assert_eq!(leaf_ver.usage, render_usage(Some("install")));

    // Lowest invalid token index wins before command/control resolution.
    let nul_after_help = parse_cli(&[String::from("--help"), String::from("bad\0tok")])
        .expect_err("NUL after --help must fail with InvalidToken");
    assert_eq!(nul_after_help.diagnostic, CliDiagnostic::InvalidToken { token_index: 1 });

    let two_nuls = parse_cli(&[String::from("a\0b"), String::from("c\0d")])
        .expect_err("lowest invalid token index must win");
    assert_eq!(two_nuls.diagnostic, CliDiagnostic::InvalidToken { token_index: 0 });

    // Leaf resolution via resolve_entry, including `--` stopping control detection.
    assert_eq!(
        resolve_entry(&s(&["install", "--", "--help"])),
        Ok(ResolvedEntry::Leaf { command_id: "install", rest_index: 1 })
    );
    assert_eq!(
        resolve_entry(&s(&["warpspace", "verify", "--mode", "FULL", "a"])),
        Ok(ResolvedEntry::Leaf { command_id: "warpspace.verify", rest_index: 2 })
    );
}
"#,
    );

    compile_and_run_generated(&source, &checks);
}

#[cfg(unix)]
#[test]
fn parse_cli_os_rejects_invalid_utf8_with_invalid_token_diagnostic() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_parser_module(&canon).expect("qw parser module should emit");

    let harness = r#"
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use parser::{CliDiagnostic, parse_cli_os, render_usage};

fn main() {
    let bad = OsString::from_vec(vec![0xff]);
    let err = parse_cli_os(&[bad]).expect_err("invalid UTF-8 must fail");
    assert_eq!(err.diagnostic, CliDiagnostic::InvalidToken { token_index: 0 });
    assert_eq!(err.usage, render_usage(None));

    let second_bad = vec![OsString::from("install"), OsString::from_vec(vec![0xff])];
    let err2 = parse_cli_os(&second_bad).expect_err("invalid UTF-8 at index 1 must fail");
    assert_eq!(err2.diagnostic, CliDiagnostic::InvalidToken { token_index: 1 });
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn parser_module_compiles_when_contract_shadows_rust_prelude_names() {
    let sdl = r#"
schema @cliTool(name: "pre", version: "0.2.0", intent: "Prelude shadow test") {
  query: Query
}
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION

enum Option { FAST FULL }
enum Result { OK ERR }

input RunArgs @cliCommand(name: "ops.run", intent: "Run ops", idempotent: true, network: false) {
  mode: Option @flag(name: "--mode")
  status: Result @flag(name: "--status")
}
"#;
    let ir = wesley_core::lower_schema_sdl(sdl).expect("lower sdl");
    let canon = wesley_cli_lowering::lower_ir(&ir).expect("lower ir");
    let source = emit_parser_module(&canon).expect("prelude-shadowing parser module should emit");

    let harness = r#"
use parser::{CliAction, ResolvedEntry, parse_cli, render_usage, resolve_entry};

fn main() {
    let argv = vec!["--version".to_owned()];
    assert_eq!(parse_cli(&argv), Ok(CliAction::Version { version: "0.2.0" }));

    let leaf = vec!["ops".to_owned(), "run".to_owned()];
    assert_eq!(
        resolve_entry(&leaf),
        Ok(ResolvedEntry::Leaf { command_id: "ops.run", rest_index: 2 })
    );
    assert!(render_usage(Some("ops")).contains("run"));
}
"#;
    compile_and_run_generated(&source, harness);
}
