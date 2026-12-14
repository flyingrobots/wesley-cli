//! Integration tests for RFC 0001 §4.2 Rust leaf token scanning.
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

fn format_argv_expr(case: &Value) -> String {
    let argv = case
        .get("argv")
        .and_then(Value::as_array)
        .expect("argv array");
    let rendered: Vec<String> = argv
        .iter()
        .map(|v| format!("{:?}", v.as_str().expect("argv string")))
        .collect();
    format!("s(&[{}])", rendered.join(", "))
}

fn format_opt_str(args: &Value, key: &str) -> String {
    match args.get(key).and_then(Value::as_str) {
        Some(v) => format!("Some(String::from({v:?}))"),
        None => "None".to_owned(),
    }
}

fn format_vec_str(items: &[Value]) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|v| format!("String::from({:?})", v.as_str().expect("string item")))
        .collect();
    format!("vec![{}]", rendered.join(", "))
}

#[test]
fn qw_positive_invocation_vectors_parse_into_exact_typed_structs() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_parser_module(&canon).expect("qw parser module should emit");

    // Oracle: corpus/cli-v1/argv/qw-argv.json (all 10 positive invocation vectors).
    let vectors = corpus_json("argv/qw-argv.json");
    let cases = vectors
        .get("cases")
        .and_then(Value::as_array)
        .expect("qw-argv.json cases");

    let mut invocation_count = 0usize;
    let mut checks = String::from(
        r#"
use parser::{CliAction, CliArgs, InstallArgs, VerifyArgs, VerifyMode, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
"#,
    );

    for case in cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        let outcome = case.get("outcome").expect("case outcome");
        if outcome.get("kind").and_then(Value::as_str) != Some("invocation") {
            continue;
        }
        invocation_count += 1;

        let argv_expr = format_argv_expr(case);
        let command = outcome
            .get("command")
            .and_then(Value::as_str)
            .expect("invocation command");
        let args = outcome.get("args").expect("invocation args");

        let expected_expr = match command {
            "install" => {
                let manifest_pos = format_opt_str(args, "manifestPos");
                let allow_dirty = args
                    .get("allowDirty")
                    .and_then(Value::as_bool)
                    .expect("allowDirty bool");
                let lock = format_opt_str(args, "lock");
                let manifest_flag = format_opt_str(args, "manifestFlag");
                let quiet = args
                    .get("quiet")
                    .and_then(Value::as_bool)
                    .expect("quiet bool");
                let root = format_opt_str(args, "root");
                let skip_sync = args
                    .get("skipSync")
                    .and_then(Value::as_bool)
                    .expect("skipSync bool");
                format!(
                    "CliAction::Command(CliArgs::Install(InstallArgs {{ \
                     manifest_pos: {manifest_pos}, \
                     allow_dirty: {allow_dirty}, \
                     lock: {lock}, \
                     manifest_flag: {manifest_flag}, \
                     quiet: {quiet}, \
                     root: {root}, \
                     skip_sync: {skip_sync} \
                     }}))"
                )
            }
            "warpspace.verify" => {
                let roots = format_vec_str(
                    args.get("roots")
                        .and_then(Value::as_array)
                        .expect("roots array"),
                );
                let mode = match args.get("mode").and_then(Value::as_str).expect("mode enum") {
                    "FAST" => "VerifyMode::Fast",
                    "FULL" => "VerifyMode::Full",
                    other => panic!("unexpected VerifyMode {other}"),
                };
                format!(
                    "CliAction::Command(CliArgs::WarpspaceVerify(VerifyArgs {{ \
                     roots: {roots}, \
                     mode: {mode} \
                     }}))"
                )
            }
            other => panic!("unexpected qw invocation command {other}"),
        };

        checks.push_str(&format!(
            "    assert_eq!(parse_cli(&{argv_expr}), Ok({expected_expr}), \"case {id}\");\n"
        ));
    }

    assert_eq!(
        invocation_count, 10,
        "expected 10 positive invocation vectors in qw-argv.json"
    );
    checks.push_str("}\n");
    compile_and_run_generated(&source, &checks);
}

#[test]
fn numeric_and_list_positive_invocation_vectors_parse_into_exact_typed_structs() {
    let canon = corpus_canon("canon/positive/numeric-and-list.canon.json");
    let source = emit_parser_module(&canon).expect("numeric-and-list parser module should emit");

    // Oracle: corpus/cli-v1/argv/numeric-and-list-argv.json (all 3 positive invocation vectors).
    let vectors = corpus_json("argv/numeric-and-list-argv.json");
    let cases = vectors
        .get("cases")
        .and_then(Value::as_array)
        .expect("numeric-and-list-argv.json cases");

    let mut invocation_count = 0usize;
    let mut checks = String::from(
        r#"
use parser::{CalcArgs, CliAction, CliArgs, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
"#,
    );

    for case in cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        let outcome = case.get("outcome").expect("case outcome");
        if outcome.get("kind").and_then(Value::as_str) != Some("invocation") {
            continue;
        }
        invocation_count += 1;

        let argv_expr = format_argv_expr(case);
        let args = outcome.get("args").expect("invocation args");
        let value = args.get("value").and_then(Value::as_i64).expect("value");
        let max = args.get("max").and_then(Value::as_i64).expect("max");
        let min = args.get("min").and_then(Value::as_i64).expect("min");
        let extra = match args.get("extra").and_then(Value::as_array) {
            Some(arr) => format!("Some({})", format_vec_str(arr)),
            None => "None".to_owned(),
        };
        let tags = match args.get("tags").and_then(Value::as_array) {
            Some(arr) => format!("Some({})", format_vec_str(arr)),
            None => "None".to_owned(),
        };

        checks.push_str(&format!(
            "    assert_eq!(\n\
             \x20       parse_cli(&{argv_expr}),\n\
             \x20       Ok(CliAction::Command(CliArgs::Calc(CalcArgs {{\n\
             \x20           value: {value},\n\
             \x20           extra: {extra},\n\
             \x20           max: {max},\n\
             \x20           min: {min},\n\
             \x20           tags: {tags},\n\
             \x20       }}))),\n\
             \x20       \"case {id}\"\n\
             \x20   );\n"
        ));
    }

    assert_eq!(
        invocation_count, 3,
        "expected 3 positive invocation vectors in numeric-and-list-argv.json"
    );
    checks.push_str("}\n");
    compile_and_run_generated(&source, &checks);
}

#[test]
fn leaf_scanner_enforces_strict_int32_and_repeated_list_and_large_rest_argv() {
    let canon = corpus_canon("canon/positive/numeric-and-list.canon.json");
    let source = emit_parser_module(&canon).expect("numeric-and-list parser module should emit");

    // Oracle: RFC 0001 §4.2 strict Int32 grammar (0 | -?[1-9][0-9]* in i32::MIN..=i32::MAX),
    // negative decimal disambiguation (^-[0-9]+$), repeated list flags across long/short/equals,
    // and non-recursive linear scanning on 10,000 rest tokens.
    let harness = r#"
use parser::{CalcArgs, CliAction, CliArgs, CliDiagnostic, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    // Strict i32 rejections on positional `value` (index 1).
    for bad in ["+1", "01", "-0", "2147483648", "-2147483649", "1.5", " 1", "1 ", "1e2", "", "-"] {
        let err = parse_cli(&s(&["calc", bad])).expect_err("invalid int positional must fail");
        assert_eq!(
            err.diagnostic,
            CliDiagnostic::InvalidType {
                command: "calc",
                field: "value",
                token_index: 1,
                expected_type: "Int",
            },
            "rejected positional {bad:?}"
        );
    }

    // Strict i32 rejections on separate flag value `--max <bad>` (index 3) and `--max=<bad>` (index 2).
    for bad in ["+1", "01", "-0", "2147483648", "-2147483649", "1.5", " 1"] {
        let err_sep = parse_cli(&s(&["calc", "0", "--max", bad]))
            .expect_err("invalid int flag value must fail");
        assert_eq!(
            err_sep.diagnostic,
            CliDiagnostic::InvalidType {
                command: "calc",
                field: "max",
                token_index: 3,
                expected_type: "Int",
            },
            "rejected separate --max {bad:?}"
        );

        let joined = format!("--max={bad}");
        let err_eq = parse_cli(&[String::from("calc"), String::from("0"), joined])
            .expect_err("invalid int equals flag value must fail");
        assert_eq!(
            err_eq.diagnostic,
            CliDiagnostic::InvalidType {
                command: "calc",
                field: "max",
                token_index: 2,
                expected_type: "Int",
            },
            "rejected --max={bad:?}"
        );
    }

    // Negative Int flag values via separate token and `=`.
    let neg_flags = parse_cli(&s(&["calc", "-42", "--max", "-5", "--min=-10"]))
        .expect("negative int flag values must parse");
    assert_eq!(
        neg_flags,
        CliAction::Command(CliArgs::Calc(CalcArgs {
            value: -42,
            extra: None,
            max: -5,
            min: -10,
            tags: None,
        }))
    );

    // Repeated list flags preserve order across long, short, and `=` forms, and split on first `=`.
    let repeated = parse_cli(&s(&[
        "calc",
        "1",
        "--tag",
        "first",
        "-t",
        "second",
        "--tag=a=b=c",
        "-t",
        "-",
    ]))
    .expect("repeated list flags must parse");
    assert_eq!(
        repeated,
        CliAction::Command(CliArgs::Calc(CalcArgs {
            value: 1,
            extra: None,
            max: 2_147_483_647,
            min: -2_147_483_648,
            tags: Some(vec![
                String::from("first"),
                String::from("second"),
                String::from("a=b=c"),
                String::from("-"),
            ]),
        }))
    );

    // Non-numeric dash token for Int flag is treated as option-like -> MissingValue.
    let missing_int = parse_cli(&s(&["calc", "0", "--max", "-t"]))
        .expect_err("non-numeric dash token after --max must fail with MissingValue");
    assert_eq!(
        missing_int.diagnostic,
        CliDiagnostic::MissingValue {
            command: "calc",
            field: "max",
            token_index: 2,
        }
    );

    // Short cluster `-ab` is rejected as UnknownOption (no POSIX clustering).
    let cluster = parse_cli(&s(&["calc", "0", "-ab"]))
        .expect_err("short cluster -ab must fail with UnknownOption");
    assert_eq!(
        cluster.diagnostic,
        CliDiagnostic::UnknownOption {
            command: "calc",
            token_index: 2,
        }
    );

    // Large rest argv (10,000 tokens): linear scan with zero stack overflow.
    let mut big_argv = Vec::with_capacity(10_002);
    big_argv.push(String::from("calc"));
    big_argv.push(String::from("7"));
    let mut expected_extra = Vec::with_capacity(10_000);
    for idx in 0..10_000usize {
        let tok = format!("tok-{idx}");
        big_argv.push(tok.clone());
        expected_extra.push(tok);
    }
    let big_res = parse_cli(&big_argv).expect("10,000 rest tokens must parse without overflow");
    assert_eq!(
        big_res,
        CliAction::Command(CliArgs::Calc(CalcArgs {
            value: 7,
            extra: Some(expected_extra),
            max: 2_147_483_647,
            min: -2_147_483_648,
            tags: None,
        }))
    );
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn leaf_scanner_handles_switches_missing_values_controls_enums_and_delimiters() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_parser_module(&canon).expect("qw parser module should emit");

    // Oracle: RFC 0001 §4.2, qw-argv.json, and PR #62 Finding 2 (left-to-right control precedence).
    let harness = r#"
use parser::{CliAction, CliArgs, CliDiagnostic, InstallArgs, VerifyArgs, VerifyMode, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    // Boolean presence switch rejects `--switch=val` with UnexpectedValue.
    let switch_val = parse_cli(&s(&["install", "--quiet=false"]))
        .expect_err("--quiet=false must fail with UnexpectedValue");
    assert_eq!(
        switch_val.diagnostic,
        CliDiagnostic::UnexpectedValue {
            command: "install",
            field: "quiet",
            token_index: 1,
        }
    );

    // Short boolean switch `-q` sets `quiet: true`.
    let short_switch = parse_cli(&s(&["install", "-q"])).expect("-q must parse");
    assert_eq!(
        short_switch,
        CliAction::Command(CliArgs::Install(InstallArgs {
            manifest_pos: None,
            allow_dirty: false,
            lock: None,
            manifest_flag: None,
            quiet: true,
            root: None,
            skip_sync: false,
        }))
    );

    // Short cluster `-ab` and `-qq` rejected as UnknownOption.
    for cluster in ["-ab", "-qq"] {
        let err = parse_cli(&s(&["install", cluster]))
            .expect_err("short cluster must fail with UnknownOption");
        assert_eq!(
            err.diagnostic,
            CliDiagnostic::UnknownOption {
                command: "install",
                token_index: 1,
            }
        );
    }

    // Missing value before flag, delimiter, end-of-argv, AND before `--help` (left-to-right precedence).
    for argv in [
        s(&["install", "--root", "--quiet"]),
        s(&["install", "--root", "--"]),
        s(&["install", "--root"]),
        s(&["install", "--root", "--help"]),
        s(&["install", "--root", "-h"]),
        s(&["install", "--root", "--version"]),
    ] {
        let err = parse_cli(&argv).expect_err("missing value must fail");
        assert_eq!(
            err.diagnostic,
            CliDiagnostic::MissingValue {
                command: "install",
                field: "root",
                token_index: 1,
            },
            "expected MissingValue at index 1 for {argv:?}"
        );
    }

    // Delimiter `--` stops option/control parsing so `--help` becomes positional.
    let after_delim = parse_cli(&s(&["install", "--", "--help"]))
        .expect("-- --help must treat --help as positional");
    assert_eq!(
        after_delim,
        CliAction::Command(CliArgs::Install(InstallArgs {
            manifest_pos: Some(String::from("--help")),
            allow_dirty: false,
            lock: None,
            manifest_flag: None,
            quiet: false,
            root: None,
            skip_sync: false,
        }))
    );

    // Duplicate non-list options across long, short, and `=`.
    let dup_long = parse_cli(&s(&["install", "--quiet", "--quiet"])).expect_err("dup --quiet");
    assert_eq!(
        dup_long.diagnostic,
        CliDiagnostic::DuplicateOption {
            command: "install",
            field: "quiet",
            token_index: 2,
            first_token_index: 1,
        }
    );
    let dup_short = parse_cli(&s(&["install", "-q", "--quiet"])).expect_err("dup -q --quiet");
    assert_eq!(
        dup_short.diagnostic,
        CliDiagnostic::DuplicateOption {
            command: "install",
            field: "quiet",
            token_index: 2,
            first_token_index: 1,
        }
    );
    let dup_val = parse_cli(&s(&["install", "--root", "a", "--root=b"])).expect_err("dup --root");
    assert_eq!(
        dup_val.diagnostic,
        CliDiagnostic::DuplicateOption {
            command: "install",
            field: "root",
            token_index: 3,
            first_token_index: 1,
        }
    );

    // Unexpected positional.
    let extra_pos = parse_cli(&s(&["install", "first", "second"])).expect_err("extra positional");
    assert_eq!(
        extra_pos.diagnostic,
        CliDiagnostic::UnexpectedPositional {
            command: "install",
            token_index: 2,
        }
    );

    // Exact case-sensitive enum matching + default enum value.
    let default_enum = parse_cli(&s(&["warpspace", "verify", "r1"]))
        .expect("default enum FAST must be populated");
    assert_eq!(
        default_enum,
        CliAction::Command(CliArgs::WarpspaceVerify(VerifyArgs {
            roots: vec![String::from("r1")],
            mode: VerifyMode::Fast,
        }))
    );

    let lower_enum = parse_cli(&s(&["warpspace", "verify", "--mode", "fast", "r1"]))
        .expect_err("lowercase enum must fail case-sensitive matching");
    assert_eq!(
        lower_enum.diagnostic,
        CliDiagnostic::InvalidType {
            command: "warpspace.verify",
            field: "mode",
            token_index: 3,
            expected_type: "VerifyMode",
        }
    );

    let eq_bad_enum = parse_cli(&s(&["warpspace", "verify", "--mode=SLOW", "r1"]))
        .expect_err("unknown enum via = must fail at token_index 2");
    assert_eq!(
        eq_bad_enum.diagnostic,
        CliDiagnostic::InvalidType {
            command: "warpspace.verify",
            field: "mode",
            token_index: 2,
            expected_type: "VerifyMode",
        }
    );

    // Missing required rest positional.
    let missing_roots = parse_cli(&s(&["warpspace", "verify"]))
        .expect_err("missing required roots must fail");
    assert_eq!(
        missing_roots.diagnostic,
        CliDiagnostic::MissingRequired {
            command: "warpspace.verify",
            field: "roots",
        }
    );
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn leaf_scanner_compiles_and_parses_when_contract_shadows_rust_prelude_names() {
    let sdl = r#"
schema @cliTool(name: "pre", version: "0.2.0", intent: "Prelude shadow leaf scan") {
  query: Query
}
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
directive @pos(index: Int!, rest: Boolean = false) on INPUT_FIELD_DEFINITION

enum Option { FAST FULL }
enum Result { OK ERR }

input RunArgs @cliCommand(name: "ops.run", intent: "Run ops", idempotent: true, network: false) {
  target: String! @pos(index: 0)
  mode: Option! = FAST @flag(name: "--mode", short: "-m")
  status: Result @flag(name: "--status")
}
"#;
    let ir = wesley_core::lower_schema_sdl(sdl).expect("lower sdl");
    let canon = wesley_cli_lowering::lower_ir(&ir).expect("lower ir");
    let source = emit_parser_module(&canon).expect("prelude-shadowing parser module should emit");

    let harness = r#"
use parser::{CliAction, CliArgs, Option as ModeOpt, Result as StatusRes, RunArgs, parse_cli};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_owned()).collect()
}

fn main() {
    let parsed = parse_cli(&s(&["ops", "run", "world", "-m", "FULL", "--status=OK"]))
        .expect("prelude-shadowing leaf command must parse");
    assert_eq!(
        parsed,
        CliAction::Command(CliArgs::OpsRun(RunArgs {
            target: String::from("world"),
            mode: ModeOpt::Full,
            status: Some(StatusRes::Ok),
        }))
    );
}
"#;
    compile_and_run_generated(&source, harness);
}
