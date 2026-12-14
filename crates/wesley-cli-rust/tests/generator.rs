//! Exercise the generator as an application would.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::Value;
use std::{fs, process::Command};
use tempfile::tempdir;
use wesley_cli_canon::decode_strict_json;
use wesley_cli_rust::{Target, emit, generate};

const SDL: &str = include_str!("tool.graphql");
const GENERATOR: &str = env!("CARGO_BIN_EXE_wesley-cli-rust");
const QW_CANON_JSON: &str = include_str!("../../../corpus/cli-v1/canon/positive/qw.canon.json");
const NUMERIC_AND_LIST_CANON_JSON: &str =
    include_str!("../../../corpus/cli-v1/canon/positive/numeric-and-list.canon.json");

fn compile_and_run_standalone(source: &str, program: &str) {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("generated.rs"), source).unwrap();
    fs::write(dir.path().join("main.rs"), program).unwrap();
    let exe = dir.path().join("run");
    let compile = Command::new("rustc")
        .current_dir(dir.path())
        .args(["--edition=2024", "-Dwarnings", "main.rs", "-o"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "rustc failed:\nstdout:\n{}\nstderr:\n{}\nsource:\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
        source
    );
    let run = Command::new(&exe).output().unwrap();
    assert!(
        run.status.success(),
        "compiled witness failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn standalone_module_compiles_and_resolves_only_declared_invocations() {
    let dir = tempdir().unwrap();
    let intent = "Check \"quoted\" \\ paths and 🦀";
    let sdl = SDL.replace(
        "Check a record",
        serde_json::to_string(intent).unwrap().trim_matches('"'),
    );
    let input = dir.path().join("tool.graphql");
    fs::write(&input, &sdl).unwrap();
    let source = compare_outputs(&input, &[]);
    assert!(!source.contains("parley_vous"));
    let ir = wesley_core::lower_schema_sdl(&sdl).unwrap();
    let canon = wesley_cli_lowering::lower_ir(&ir).unwrap();
    let fingerprint = wesley_cli_canon::fingerprint_v1(&canon).unwrap();
    let program = r#"
pub mod generated;
use generated::*;

fn main() {
    assert_eq!((TOOL, VERSION), ("sample", "1.2.3"));
    assert_eq!(FINGERPRINT, "DIGEST");
    assert_eq!(COMMANDS.len(), 2);

    let check = lookup("check").unwrap();
    assert_eq!(check.args_type, "CheckArgs");
    assert_eq!(check.intent, EXPECTED_INTENT);
    assert!(!check.network && !check.idempotent && !check.human);
    assert_eq!(check.emits, &[ResultRef { id: "sample.check", version: "2.0.1" }]);
    assert_eq!(CheckResult::RESULT_REF, check.emits[0]);
    let result = CheckResult { ok: true };
    assert!(result.ok);

    let view = lookup("view").unwrap();
    assert!(view.emits.is_empty() && view.idempotent && view.human);

    assert!(INVOCATION_SCHEMA_JSON.contains("\"oneOf\""));
    assert!(command_arg_schema("check").is_some());
    assert!(command_arg_schema("view").is_some());
    let res_schema = result_schema("sample.check", "2.0.1").unwrap();
    assert_eq!(res_schema.root_type, "CheckResult");

    assert_eq!(
        parse(&["check".into()]),
        Ok(CliAction::Command(CliArgs::Check(CheckArgs {})))
    );
    assert_eq!(
        parse_cli(&["view".into()]),
        Ok(CliAction::Command(CliArgs::View(ViewArgs { human: false })))
    );
    assert_eq!(
        parse_cli(&["view".into(), "--human".into()]),
        Ok(CliAction::Command(CliArgs::View(ViewArgs { human: true })))
    );
    assert_eq!(
        parse_cli_os(&[std::ffi::OsString::from("check")]),
        Ok(CliAction::Command(CliArgs::Check(CheckArgs {})))
    );
    assert_eq!(
        resolve_entry(&["check".into()]),
        Ok(ResolvedEntry::Leaf {
            command_id: "check",
            rest_index: 1,
        })
    );
    assert!(render_usage(None).contains("sample"));
    assert!(render_usage(Some("view")).contains("--human"));

    assert_eq!(
        parse(&["check".into(), "--human".into()])
            .unwrap_err()
            .diagnostic
            .code(),
        "cli.unknown_option"
    );
    assert_eq!(
        parse(&["unknown".into()]).unwrap_err().diagnostic.code(),
        "cli.unknown_command"
    );
    assert_eq!(
        parse(&[]).unwrap_err().diagnostic.code(),
        "cli.missing_command"
    );
    assert_eq!(
        parse(&["--version".into()]),
        Ok(CliAction::Version { version: "1.2.3" })
    );
    assert!(matches!(
        parse(&["--help".into()]),
        Ok(CliAction::Help { command: None, .. })
    ));
}
"#
    .replace("DIGEST", &fingerprint)
    .replace("EXPECTED_INTENT", &format!("{intent:?}"));
    compile_and_run_standalone(&source, &program);
}

#[test]
fn standalone_emit_qw_canon_compiles_and_runs() {
    let canon = decode_strict_json(QW_CANON_JSON).unwrap();
    let fingerprint = wesley_cli_canon::fingerprint_v1(&canon).unwrap();
    let source = emit(&canon, Target::Standalone).unwrap();
    assert!(!source.contains("parley_vous"));

    let program = r#"
pub mod generated;
use generated::*;

fn main() {
    assert_eq!((TOOL, VERSION), ("qw", "1.0.0"));
    assert_eq!(FINGERPRINT, "DIGEST");
    assert_eq!(COMMANDS.len(), 2);

    let install = lookup("install").unwrap();
    assert!(install.network && !install.idempotent && !install.human);
    assert_eq!(install.emits, &[InstallResult::RESULT_REF]);

    let verify = lookup("warpspace.verify").unwrap();
    assert!(!verify.network && verify.idempotent && !verify.human);
    assert!(verify.emits.is_empty());

    assert_eq!(
        parse(&[
            "warpspace".into(),
            "verify".into(),
            "--mode".into(),
            "FULL".into(),
            "rootA".into(),
            "rootB".into(),
        ]),
        Ok(CliAction::Command(CliArgs::WarpspaceVerify(VerifyArgs {
            roots: vec!["rootA".into(), "rootB".into()],
            mode: VerifyMode::Full,
        })))
    );

    let excl_err = parse(&[
        "install".into(),
        "--manifest".into(),
        "a.toml".into(),
        "b.toml".into(),
    ])
    .unwrap_err();
    assert_eq!(excl_err.diagnostic.code(), "cli.mutually_exclusive");

    let res = InstallResult {
        kind: "ok".into(),
        lock_path: "qw.lock".into(),
        manifest_path: "qw.toml".into(),
        ok: true,
        root: ".".into(),
    };
    assert!(res.ok);

    assert!(INVOCATION_SCHEMA_JSON.contains("\"oneOf\""));
    assert!(command_arg_schema("install").is_some());
    assert!(command_arg_schema("warpspace.verify").is_some());
    assert!(result_schema("qw.install.result", "1.0.0").is_some());
}
"#
    .replace("DIGEST", &fingerprint);

    compile_and_run_standalone(&source, &program);
}

#[test]
fn standalone_emit_numeric_and_list_canon_compiles_and_runs() {
    let canon = decode_strict_json(NUMERIC_AND_LIST_CANON_JSON).unwrap();
    let source = emit(&canon, Target::Standalone).unwrap();

    let program = r#"
pub mod generated;
use generated::*;

fn main() {
    assert_eq!((TOOL, VERSION), ("numtool", "0.1.0"));
    assert_eq!(
        parse(&[
            "calc".into(),
            "-42".into(),
            "-t".into(),
            "alpha".into(),
            "--tag=beta".into(),
            "extra1".into(),
        ]),
        Ok(CliAction::Command(CliArgs::Calc(CalcArgs {
            value: -42,
            extra: Some(vec!["extra1".into()]),
            max: i32::MAX,
            min: i32::MIN,
            tags: Some(vec!["alpha".into(), "beta".into()]),
        })))
    );
    assert!(command_arg_schema("calc").is_some());
    assert!(RESULT_SCHEMAS.is_empty());
}
"#;

    compile_and_run_standalone(&source, program);
}

#[test]
fn standalone_generate_network_multiword_and_shared_enum_compiles_and_runs() {
    let sdl = r#"
schema @cliTool(name: "syncer", version: "2.1.0", intent: "Sync remote workspaces") {
  query: Query
}
type Query { version: String! }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(
  name: String!
  intent: String!
  idempotent: Boolean!
  network: Boolean!
  emits: [String!]! = []
) on INPUT_OBJECT
directive @pos(index: Int!, rest: Boolean = false) on INPUT_FIELD_DEFINITION
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
directive @cliResult(id: String!, version: String!) on OBJECT

enum SyncMode {
  SAFE
  FORCE
}

input SyncPushArgs @cliCommand(
  name: "sync.push"
  intent: "Push local files to remote"
  idempotent: false
  network: true
  emits: ["SyncReport"]
) {
  remote: String! @pos(index: 0)
  paths: [String!]! @pos(index: 1, rest: true)
  mode: SyncMode! = SAFE @flag(name: "--mode", short: "-m")
  limit: Int! = 10 @flag(name: "--limit")
}

type SyncReport @cliResult(id: "syncer.push.report", version: "1.0.0") {
  mode: SyncMode!
  pushed: Int!
}
"#;

    let source = generate(sdl, Target::Standalone).unwrap();
    let program = r#"
pub mod generated;
use generated::*;

fn main() {
    let cmd = lookup("sync.push").unwrap();
    assert!(cmd.network && !cmd.idempotent && !cmd.human);
    assert_eq!(cmd.emits, &[SyncReport::RESULT_REF]);

    let action = parse(&[
        "sync".into(),
        "push".into(),
        "origin".into(),
        "a.txt".into(),
        "b.txt".into(),
        "-m".into(),
        "FORCE".into(),
        "--limit=5".into(),
    ])
    .unwrap();
    let CliAction::Command(CliArgs::SyncPush(args)) = action else {
        panic!("expected SyncPush command");
    };
    assert_eq!(args.remote, "origin");
    assert_eq!(args.paths, vec!["a.txt", "b.txt"]);
    assert_eq!(args.mode, SyncMode::Force);
    assert_eq!(args.limit, 5);

    // Shared enum is usable identically across args and result structs.
    let report = SyncReport {
        mode: args.mode,
        pushed: 2,
    };
    assert_eq!(report.mode.as_str(), "FORCE");
    assert_eq!(SyncMode::parse("SAFE"), Some(SyncMode::Safe));
    assert!(result_schema("syncer.push.report", "1.0.0").is_some());
}
"#;

    compile_and_run_standalone(&source, program);
}

#[test]
fn standalone_rejects_invalid_canon_and_colliding_identifiers() {
    let mut invalid = decode_strict_json(QW_CANON_JSON).unwrap();
    invalid.tool.version = "not-semver".to_owned();
    assert!(emit(&invalid, Target::Standalone).is_err());

    let colliding_sdl = r#"
schema @cliTool(name: "bad", version: "1.0.0", intent: "Collision test") {
  query: Query
}
type Query { version: String! }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(
  name: String!
  intent: String!
  idempotent: Boolean!
  network: Boolean!
  emits: [String!]! = []
) on INPUT_OBJECT
directive @cliResult(id: String!, version: String!) on OBJECT

input CheckArgs @cliCommand(
  name: "check"
  intent: "Check"
  idempotent: true
  network: false
  emits: ["ResultSchemaEntry"]
)

type ResultSchemaEntry @cliResult(id: "bad.entry", version: "1.0.0") {
  ok: Boolean!
}
"#;
    let err = generate(colliding_sdl, Target::Standalone).unwrap_err();
    assert!(
        err.to_string().contains("invalid Rust identifier"),
        "expected invalid Rust identifier error, got: {err}"
    );
}

#[test]
fn native_generation_is_repeatable_across_stdout_and_files() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("input.graphql");
    fs::write(&input, SDL).unwrap();
    let generated = compare_outputs(&input, &["--parley-vous"]);
    assert!(generated.contains("parley_vous::bridge"));
    assert!(generated.contains("ToolDeclaration"));
    assert!(generated.contains("sample.check"));
}

fn compare_outputs(input: &std::path::Path, options: &[&str]) -> String {
    let file = input.with_extension("rs");
    let mut cmd = Command::new(GENERATOR);
    cmd.args(options).arg(input);
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = String::from_utf8(output.stdout).unwrap();
    assert_eq!(line.lines().count(), 1, "expected one source event");
    assert!(line.ends_with('\n'));
    validate(&line);
    let event: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(event["event"], "source");
    let source = event["source"].as_str().unwrap();
    let written = cmd.arg("-o").arg(&file).output().unwrap();
    assert!(written.status.success() && written.stdout.is_empty());
    assert_eq!(fs::read(file).unwrap(), source.as_bytes());
    assert_raw(input, options, "--human", source);
    assert_raw(input, options, "--humanize", source);
    source.to_owned()
}

fn assert_raw(input: &std::path::Path, options: &[&str], flag: &str, source: &str) {
    let raw = Command::new(GENERATOR)
        .args(options)
        .arg(input)
        .arg(flag)
        .output()
        .unwrap();
    assert!(raw.status.success() && raw.stderr.is_empty());
    assert_eq!(raw.stdout, source.as_bytes());
}

fn refuses(input: &str, options: &[&str], message: &str) {
    let dir = tempdir().unwrap();
    let sdl = dir.path().join("tool.graphql");
    let file = dir.path().join("output.rs");
    fs::write(&sdl, input).unwrap();
    fs::write(&file, "prior").unwrap();
    let output = Command::new(GENERATOR)
        .args(options)
        .arg(sdl)
        .arg("-o")
        .arg(&file)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read_to_string(file).unwrap(), "prior");
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert!(
        diagnostic.contains(message),
        "expected {message}, got {diagnostic}"
    );
    validate(&diagnostic);
}

fn validate(line: &str) {
    let value: Value = serde_json::from_str(line).unwrap();
    let output = Command::new(GENERATOR).arg("--schema").output().unwrap();
    assert!(output.status.success());
    let schema: Value = serde_json::from_slice(&output.stdout).unwrap();
    let validator = jsonschema::validator_for(&schema["schema"]).unwrap();
    validator.validate(&value).unwrap();
    validator.validate(&schema).unwrap();
}

#[test]
fn help_describes_the_native_option_and_declares_its_schema() {
    let output = Command::new(GENERATOR).arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    let mut lines = help.lines();
    let usage = lines.next().unwrap();
    assert!(usage.contains("--parley-vous"));
    assert!(usage.contains("source") && usage.contains("JSON"));
    validate(usage);
    validate(lines.next().unwrap());
    assert!(lines.next().is_none());
}

#[test]
fn malformed_input_preserves_the_old_file() {
    refuses("schema {", &[], "invalid Wesley");
}

#[test]
fn parley_vous_accepts_qw_canon_and_emits_resolved_adapter() {
    let canon = decode_strict_json(QW_CANON_JSON).unwrap();
    let source = emit(&canon, Target::ParleyVous).unwrap();
    assert!(source.contains("parley_vous::bridge"));
    assert!(source.contains("pub fn to_resolved_json"));
    assert!(source.contains("pub struct CommandPolicy"));
    assert!(source.contains("pub fn tool_declaration"));
    assert!(source.contains("pub fn strip_writer_flags"));
    assert!(source.contains("pub fn prepare_run"));
    assert!(source.contains("pub fn run_with_adapter"));
    assert!(source.contains("warpspace.verify"));
}

#[test]
fn parley_vous_accepts_network_and_general_flags_contracts() {
    let sdl = r#"
schema @cliTool(name: "gh-wait", version: "0.2.0", intent: "Wait on GitHub checks") {
  query: Query
}
type Query { version: String! }
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(
  name: String!
  intent: String!
  idempotent: Boolean!
  network: Boolean!
  emits: [String!]! = []
) on INPUT_OBJECT
directive @pos(index: Int!, rest: Boolean = false) on INPUT_FIELD_DEFINITION
directive @flag(name: String!, short: String) on INPUT_FIELD_DEFINITION
directive @cliResult(id: String!, version: String!) on OBJECT

input PrWaitArgs @cliCommand(
  name: "pr.wait"
  intent: "Wait for pull request checks"
  idempotent: true
  network: true
  emits: ["WaitResult"]
) {
  pr: Int! @pos(index: 0)
  repo: String @flag(name: "--repo", short: "-R")
  interval: Int! = 15 @flag(name: "--interval")
}

type WaitResult @cliResult(id: "gh-wait.pr.result", version: "1.0.0") {
  passed: Boolean!
}
"#;
    let source = generate(sdl, Target::ParleyVous).unwrap();
    assert!(source.contains("pub fn to_resolved_json"));
    assert!(source.contains("gh-wait.pr.result"));
    assert!(source.contains("network: true"));
    assert!(source.contains("pub fn run_with_adapter"));
}

#[test]
fn parley_vous_rejects_reserved_writer_result_ids() {
    refuses(
        &SDL.replace("sample.check", "parley-vous.check"),
        &["--parley-vous"],
        "reserved writer result",
    );
}

#[test]
fn parley_vous_preserves_standalone_base_body_and_rejects_export_collisions() {
    let standalone = generate(SDL, Target::Standalone).unwrap();
    let native = generate(SDL, Target::ParleyVous).unwrap();
    let standalone_body = standalone
        .strip_prefix(
            "// Generated by wesley-cli-rust. Do not edit.\n#![allow(dead_code, non_camel_case_types)]\n",
        )
        .expect("standalone header");
    let native_body = native
        .strip_prefix("// Generated by wesley-cli-rust --parley-vous. Do not edit.\n")
        .expect("native header");
    assert!(
        native_body.starts_with(standalone_body),
        "Target::ParleyVous must preserve the standalone base module verbatim"
    );

    let colliding = SDL.replace("input CheckArgs", "input CommandPolicy");
    let err = generate(&colliding, Target::ParleyVous)
        .expect_err("CommandPolicy collision must fail closed in ParleyVous mode");
    assert!(
        matches!(err, wesley_cli_rust::Error::InvalidIdentifier { ref name, .. } if name == "CommandPolicy"),
        "expected InvalidIdentifier for CommandPolicy, got {err:?}"
    );
}
