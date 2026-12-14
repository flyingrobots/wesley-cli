//! Integration tests for dependency-free Rust domain type emission.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly"
)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::tempdir;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_rust::{Error, emit_domain_types};

fn corpus_canon(rel: &str) -> CanonV1 {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/cli-v1")
        .join(rel);
    let raw = fs::read_to_string(&path).expect("corpus canon should exist");
    decode_strict_json(&raw).expect("corpus canon should decode strictly")
}

fn compile_and_run_generated(generated: &str, harness_main: &str) {
    let dir = tempdir().expect("temp dir");
    let gen_path = dir.path().join("domain.rs");
    let main_path = dir.path().join("main.rs");
    let bin_path = dir.path().join("harness");

    fs::write(&gen_path, generated).expect("write generated rust");
    fs::write(&main_path, format!("mod domain;\n{harness_main}")).expect("write harness");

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
fn qw_domain_types_compile_std_only_and_expose_all_rfc_diagnostics() {
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let source = emit_domain_types(&canon).expect("qw domain types should emit");
    assert!(source.contains("pub enum VerifyMode"));
    assert!(source.contains("pub struct InstallArgs"));
    assert!(source.contains("pub struct VerifyArgs"));
    assert!(source.contains("pub enum CliArgs"));
    assert!(source.contains("pub enum CliAction"));
    assert!(source.contains("pub enum CliDiagnostic"));
    assert!(source.contains("pub struct CliError"));
    assert!(source.contains("pub type ParseResult"));

    let harness = r#"
use domain::{
    CliAction, CliArgs, CliDiagnostic, CliError, InstallArgs, ParseResult, VerifyArgs, VerifyMode,
};

fn main() {
    assert_eq!(VerifyMode::Fast.as_str(), "FAST");
    assert_eq!(VerifyMode::Full.as_str(), "FULL");
    assert_eq!(VerifyMode::parse("FAST"), Some(VerifyMode::Fast));
    assert_eq!(VerifyMode::parse("fast"), None);

    let install = CliArgs::Install(InstallArgs {
        manifest_pos: Some("warpspace.toml".to_owned()),
        manifest_flag: None,
        root: None,
        lock: None,
        allow_dirty: false,
        skip_sync: true,
        quiet: false,
    });
    assert_eq!(install.command_id(), "install");

    let verify = CliArgs::WarpspaceVerify(VerifyArgs {
        mode: VerifyMode::Full,
        roots: vec!["a".to_owned(), "b".to_owned()],
    });
    assert_eq!(verify.command_id(), "warpspace.verify");

    let ok_action: ParseResult = Ok(CliAction::Command(install));
    assert!(ok_action.is_ok());
    let help_action = CliAction::Help {
        command: Some("warpspace"),
        text: "usage",
    };
    let version_action = CliAction::Version { version: "1.0.0" };
    assert_ne!(help_action, version_action);

    // Verify all 12 RFC 0001 Table 4.1 diagnostic codes and structured fields.
    let diagnostics = [
        (CliDiagnostic::InvalidToken { token_index: 0 }, "cli.invalid_token"),
        (CliDiagnostic::MissingCommand { command_prefix: "" }, "cli.missing_command"),
        (CliDiagnostic::UnknownCommand { command_prefix: "", token_index: 0 }, "cli.unknown_command"),
        (CliDiagnostic::UnexpectedControl { command: Some("install"), command_prefix: None, token_index: 1 }, "cli.unexpected_control"),
        (CliDiagnostic::UnexpectedControl { command: None, command_prefix: Some("warpspace"), token_index: 1 }, "cli.unexpected_control"),
        (CliDiagnostic::UnknownOption { command: "install", token_index: 1 }, "cli.unknown_option"),
        (CliDiagnostic::DuplicateOption { command: "install", field: "quiet", token_index: 2, first_token_index: 1 }, "cli.duplicate_option"),
        (CliDiagnostic::MissingValue { command: "install", field: "root", token_index: 1 }, "cli.missing_value"),
        (CliDiagnostic::UnexpectedValue { command: "install", field: "quiet", token_index: 1 }, "cli.unexpected_value"),
        (CliDiagnostic::InvalidType { command: "warpspace.verify", field: "mode", token_index: 3, expected_type: "VerifyMode" }, "cli.invalid_type"),
        (CliDiagnostic::UnexpectedPositional { command: "install", token_index: 2 }, "cli.unexpected_positional"),
        (CliDiagnostic::MutuallyExclusive { command: "install", group: "manifestSource", fields: vec!["manifestPos", "manifestFlag"], token_index: 2 }, "cli.mutually_exclusive"),
        (CliDiagnostic::MissingRequired { command: "warpspace.verify", field: "roots" }, "cli.missing_required"),
    ];
    for (diag, expected_code) in diagnostics {
        assert_eq!(diag.code(), expected_code);
        let err = CliError {
            diagnostic: diag,
            message: "bad args".to_owned(),
            usage: "usage",
        };
        assert_eq!(err.to_string(), "bad args");
    }
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn numeric_and_list_domain_types_compile_with_i32_and_lists() {
    let canon = corpus_canon("canon/positive/numeric-and-list.canon.json");
    let source = emit_domain_types(&canon).expect("numeric-and-list domain types should emit");

    let harness = r#"
use domain::{CalcArgs, CliArgs};

fn main() {
    let calc = CliArgs::Calc(CalcArgs {
        value: -42_i32,
        extra: Some(vec!["tail".to_owned()]),
        max: i32::MAX,
        min: i32::MIN,
        tags: Some(vec!["alpha".to_owned(), "beta".to_owned()]),
    });
    assert_eq!(calc.command_id(), "calc");
}
"#;
    compile_and_run_generated(&source, harness);
}

#[test]
fn rust_keywords_are_escaped_and_builtin_or_colliding_names_are_rejected() {
    let sdl = r#"
schema @cliTool(name: "kw", version: "1.0.0", intent: "Keyword test") {
  query: Query
}
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @pos(index: Int!, rest: Boolean = false) on INPUT_FIELD_DEFINITION
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION

input RunArgs @cliCommand(name: "run", intent: "Run with keyword fields", idempotent: true, network: false) {
  type: String @flag(name: "--type")
  match: Int! = 0 @flag(name: "--match")
  impl: Boolean @flag(name: "--impl")
  URLPath: String @flag(name: "--url-path")
}
"#;
    let ir = wesley_core::lower_schema_sdl(sdl).expect("lower sdl");
    let canon = wesley_cli_lowering::lower_ir(&ir).expect("lower ir");
    let source = emit_domain_types(&canon).expect("keyword fields should escape cleanly");

    let harness = r#"
use domain::RunArgs;

fn main() {
    let args = RunArgs {
        r#type: Some("x".to_owned()),
        r#match: 42,
        r#impl: Some(true),
        url_path: Some("/v1".to_owned()),
    };
    assert_eq!(args.r#type.as_deref(), Some("x"));
    assert_eq!(args.r#match, 42);
    assert_eq!(args.r#impl, Some(true));
    assert_eq!(args.url_path.as_deref(), Some("/v1"));
}
"#;
    compile_and_run_generated(&source, harness);

    // Built-in name collision (CliArgs) must fail closed.
    let colliding_sdl = r#"
schema @cliTool(name: "bad", version: "1.0.0", intent: "Collision test") {
  query: Query
}
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION

input CliArgs @cliCommand(name: "run", intent: "Collides with CliArgs", idempotent: true, network: false) {
  ok: Boolean! = false @flag(name: "--ok")
}
"#;
    let bad_ir = wesley_core::lower_schema_sdl(colliding_sdl).expect("lower colliding sdl");
    let bad_canon = wesley_cli_lowering::lower_ir(&bad_ir).expect("lower colliding ir");
    let err = emit_domain_types(&bad_canon).expect_err("CliArgs collision must fail closed");
    assert!(
        matches!(err, Error::InvalidIdentifier { ref name, .. } if name == "CliArgs"),
        "expected InvalidIdentifier for CliArgs, got {err:?}"
    );

    // Snake_case field collision (fooBar vs foo_bar) must fail closed.
    let field_collision_sdl = r#"
schema @cliTool(name: "bad2", version: "1.0.0", intent: "Field collision") {
  query: Query
}
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION

input RunArgs @cliCommand(name: "run", intent: "Colliding fields", idempotent: true, network: false) {
  fooBar: String @flag(name: "--foo-bar")
  foo_bar: String @flag(name: "--foo-bar-alt")
}
"#;
    let fc_ir = wesley_core::lower_schema_sdl(field_collision_sdl).expect("lower fc sdl");
    let fc_canon = wesley_cli_lowering::lower_ir(&fc_ir).expect("lower fc ir");
    let fc_err =
        emit_domain_types(&fc_canon).expect_err("snake_case field collision must fail closed");
    assert!(
        matches!(fc_err, Error::InvalidIdentifier { .. }),
        "expected InvalidIdentifier for field collision, got {fc_err:?}"
    );
}

#[test]
fn prelude_names_compile_and_primitives_or_collisions_fail_closed() {
    // Prelude type name `Option` and snake_case type name `foo_bar` must compile cleanly under -Dwarnings.
    let prelude_sdl = r#"
schema @cliTool(name: "pre", version: "1.0.0", intent: "Prelude test") {
  query: Query
}
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION

enum Option { FAST FULL }
input foo_bar @cliCommand(name: "run", intent: "Uses Option enum", idempotent: true, network: false) {
  mode: Option @flag(name: "--mode")
  dryRun: Boolean @flag(name: "--dry-run")
}
"#;
    let pre_ir = wesley_core::lower_schema_sdl(prelude_sdl).expect("lower prelude sdl");
    let pre_canon = wesley_cli_lowering::lower_ir(&pre_ir).expect("lower prelude ir");
    let pre_src = emit_domain_types(&pre_canon).expect("prelude enum name should emit cleanly");
    let pre_harness = r#"
fn main() {
    let args = domain::foo_bar {
        mode: Some(domain::Option::Fast),
        dry_run: Some(true),
    };
    assert_eq!(args.mode, Some(domain::Option::Fast));
    assert_eq!(domain::Option::parse("FULL"), Some(domain::Option::Full));
}
"#;
    compile_and_run_generated(&pre_src, pre_harness);

    // Primitive type name `i32`, unescapable keyword `self`, enum variant collision, and CliArgs variant collision must fail closed.
    let bad_cases = [
        (
            "primitive",
            r#"
schema @cliTool(name: "p", version: "1.0.0", intent: "Prim") { query: Query }
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
input i32 @cliCommand(name: "run", intent: "Prim", idempotent: true, network: false) { x: String @flag(name: "--x") }
"#,
        ),
        (
            "unescapable_self",
            r#"
schema @cliTool(name: "p", version: "1.0.0", intent: "Self") { query: Query }
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
input RunArgs @cliCommand(name: "run", intent: "Self", idempotent: true, network: false) { self: String @flag(name: "--self") }
"#,
        ),
        (
            "enum_variant_collision",
            r#"
schema @cliTool(name: "p", version: "1.0.0", intent: "Enum") { query: Query }
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
enum Mode { FOO_BAR FooBar }
input RunArgs @cliCommand(name: "run", intent: "Enum", idempotent: true, network: false) { mode: Mode @flag(name: "--mode") }
"#,
        ),
        (
            "cli_args_variant_collision",
            r#"
schema @cliTool(name: "p", version: "1.0.0", intent: "Cmd") { query: Query }
type Query { _cli: Boolean }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!, emits: [String!]! = []) on INPUT_OBJECT
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
input AArgs @cliCommand(name: "foo.bar", intent: "A", idempotent: true, network: false) { a: String @flag(name: "--a") }
input BArgs @cliCommand(name: "foo-bar", intent: "B", idempotent: true, network: false) { b: String @flag(name: "--b") }
"#,
        ),
    ];

    for (label, sdl) in bad_cases {
        let ir = wesley_core::lower_schema_sdl(sdl).expect("lower bad case");
        let canon = wesley_cli_lowering::lower_ir(&ir).expect("lower ir");
        let err = emit_domain_types(&canon).expect_err(label);
        assert!(
            matches!(err, Error::InvalidIdentifier { .. }),
            "case {label}: expected InvalidIdentifier, got {err:?}"
        );
    }
}
