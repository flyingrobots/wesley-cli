//! Hermetic regression witnesses for SLAPS-shaped and Axio-shaped consumer contracts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use std::{fs, process::Command};
use tempfile::tempdir;
use wesley_cli_rust::{Target, generate};

const SLAPS_FINGERPRINT: &str = "a3162c0a0589525a2c85c5dbd6ed2e64dcaac2a311e1e331cd80fb20eda44208";
const AXIO_FINGERPRINT: &str = "23453e69e83f3985e3d86606ed2204afdc5df9d72d4fbeed95c6fe6724b58bf5";

const SLAPS_SDL: &str = r#"
directive @cliTool(name: String!, version: String!, intent: String!) on SCHEMA
directive @cliCommand(name: String!, intent: String!, idempotent: Boolean!, network: Boolean!) on INPUT_OBJECT
directive @flag(name: String!) on INPUT_FIELD_DEFINITION

schema @cliTool(name: "slaps", version: "0.1.0", intent: "Inspect a local precedence graph.") {
  query: Query
}

type Query {
  version: String!
}

input FrontierArgs @cliCommand(
  name: "frontier"
  intent: "Read one JSON object containing tasks and completed IDs from stdin."
  idempotent: true
  network: false
) {
  human: Boolean! = false @flag(name: "--human")
}

input ReplayArgs @cliCommand(
  name: "replay"
  intent: "Recover the next batch and unresolved actions from one offline record."
  idempotent: true
  network: false
) {
  human: Boolean! = false @flag(name: "--human")
}
"#;

const AXIO_SDL: &str = r#"
schema @cliTool(name: "axio", version: "0.1.0", intent: "Check the frozen M0 comparison corpus") {
  query: Query
}

type Query { _cli: Boolean }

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
  intent: "Verify the frozen cases in docs/m0 from the Axio repository root"
  idempotent: true
  network: false
  emits: ["CheckResult"]
)

type CheckResult @cliResult(id: "axio.check.result", version: "1.0.0") {
  ok: Boolean!
  cases: Int!
  reason: String!
  canon: String!
}
"#;

fn compile_and_run_standalone(source: &str, program: &str) {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("generated.rs"), source).unwrap();
    fs::write(dir.path().join("main.rs"), program).unwrap();
    let exe = dir.path().join("witness");
    let compile = Command::new("rustc")
        .current_dir(dir.path())
        .args(["--edition=2024", "-Dwarnings", "main.rs", "-o"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "rustc failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
    );
    let run = Command::new(&exe).output().unwrap();
    assert!(
        run.status.success(),
        "compiled witness failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );
}

#[test]
fn slaps_schema_generates_deterministically_and_preserves_fingerprint() {
    let ir = wesley_core::lower_schema_sdl(SLAPS_SDL).unwrap();
    let canon = wesley_cli_lowering::lower_ir(&ir).unwrap();
    let digest = wesley_cli_canon::fingerprint_v1(&canon).unwrap();
    assert_eq!(digest, SLAPS_FINGERPRINT);

    let standalone_a = generate(SLAPS_SDL, Target::Standalone).unwrap();
    let standalone_b = generate(SLAPS_SDL, Target::Standalone).unwrap();
    assert_eq!(standalone_a, standalone_b);
    assert!(standalone_a.contains(SLAPS_FINGERPRINT));
    assert!(!standalone_a.contains("parley_vous"));

    let pv_a = generate(SLAPS_SDL, Target::ParleyVous).unwrap();
    let pv_b = generate(SLAPS_SDL, Target::ParleyVous).unwrap();
    assert_eq!(pv_a, pv_b);
    assert!(pv_a.contains(SLAPS_FINGERPRINT));
    assert!(pv_a.contains("pub fn strip_writer_flags("));
    assert!(pv_a.contains("pub struct CommandPolicy"));
    assert!(pv_a.contains("pub fn summary("));
    assert!(pv_a.contains("pub fn lifecycle("));
    assert!(pv_a.contains("pub fn declaration("));
    assert!(pv_a.contains("pub fn parley_vous_result_schema("));
}

#[test]
fn axio_schema_generates_deterministically_and_preserves_fingerprint() {
    let ir = wesley_core::lower_schema_sdl(AXIO_SDL).unwrap();
    let canon = wesley_cli_lowering::lower_ir(&ir).unwrap();
    let digest = wesley_cli_canon::fingerprint_v1(&canon).unwrap();
    assert_eq!(digest, AXIO_FINGERPRINT);

    let standalone_a = generate(AXIO_SDL, Target::Standalone).unwrap();
    let standalone_b = generate(AXIO_SDL, Target::Standalone).unwrap();
    assert_eq!(standalone_a, standalone_b);
    assert!(standalone_a.contains(AXIO_FINGERPRINT));
    assert!(standalone_a.contains("pub struct CheckResult"));
    assert!(standalone_a.contains("\"axio.check.result\""));
    assert!(!standalone_a.contains("parley_vous"));

    let pv_a = generate(AXIO_SDL, Target::ParleyVous).unwrap();
    let pv_b = generate(AXIO_SDL, Target::ParleyVous).unwrap();
    assert_eq!(pv_a, pv_b);
    assert!(pv_a.contains(AXIO_FINGERPRINT));
    assert!(pv_a.contains("pub fn strip_writer_flags("));
    assert!(pv_a.contains("pub struct CommandPolicy"));
    assert!(pv_a.contains("pub fn declaration("));
    assert!(pv_a.contains("pub fn parley_vous_result_schema("));
}

#[test]
fn slaps_standalone_binding_compiles_and_executes_consumer_contract() {
    let source = generate(SLAPS_SDL, Target::Standalone).unwrap();
    let program = r#"
pub mod generated;
use generated::*;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| (*s).to_owned()).collect()
}

fn main() {
    assert_eq!(TOOL, "slaps");
    assert_eq!(VERSION, "0.1.0");
    assert_eq!(
        FINGERPRINT,
        "a3162c0a0589525a2c85c5dbd6ed2e64dcaac2a311e1e331cd80fb20eda44208"
    );
    assert_eq!(COMMANDS.len(), 2);

    let frontier = lookup("frontier").unwrap();
    assert_eq!(frontier.args_type, "FrontierArgs");
    assert!(frontier.idempotent && !frontier.network && frontier.human);
    assert!(frontier.emits.is_empty());

    let replay = lookup("replay").unwrap();
    assert_eq!(replay.args_type, "ReplayArgs");
    assert!(replay.idempotent && !replay.network && replay.human);
    assert!(replay.emits.is_empty());
    assert!(lookup("unknown").is_none());

    assert_eq!(
        parse(&args(&["frontier"])),
        Ok(CliAction::Command(CliArgs::Frontier(FrontierArgs {
            human: false,
        })))
    );
    assert_eq!(
        parse(&args(&["frontier", "--human"])),
        Ok(CliAction::Command(CliArgs::Frontier(FrontierArgs {
            human: true,
        })))
    );
    assert_eq!(
        parse(&args(&["replay"])),
        Ok(CliAction::Command(CliArgs::Replay(ReplayArgs {
            human: false,
        })))
    );
    assert_eq!(
        parse(&args(&["replay", "--human"])),
        Ok(CliAction::Command(CliArgs::Replay(ReplayArgs {
            human: true,
        })))
    );

    assert!(matches!(
        parse(&args(&["--help"])),
        Ok(CliAction::Help { command: None, .. })
    ));
    assert!(matches!(
        parse(&args(&["frontier", "--help"])),
        Ok(CliAction::Help {
            command: Some("frontier"),
            ..
        })
    ));

    assert!(parse(&args(&[])).is_err());
    assert!(parse(&args(&["unknown"])).is_err());
    assert!(parse(&args(&["frontier", "extra"])).is_err());
    assert!(parse(&args(&["frontier", "--unknown"])).is_err());
    assert!(parse(&args(&["frontier", "--human", "--human"])).is_err());

    assert!(INVOCATION_SCHEMA_JSON.contains("\"FrontierArgs\""));
    assert!(INVOCATION_SCHEMA_JSON.contains("\"ReplayArgs\""));
    assert!(command_arg_schema("frontier").is_some());
    assert!(command_arg_schema("replay").is_some());
    assert!(RESULT_SCHEMAS.is_empty());
}
"#;
    compile_and_run_standalone(&source, program);
}

#[test]
fn axio_standalone_binding_compiles_and_executes_consumer_contract() {
    let source = generate(AXIO_SDL, Target::Standalone).unwrap();
    let program = r#"
pub mod generated;
use generated::*;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| (*s).to_owned()).collect()
}

fn main() {
    assert_eq!(TOOL, "axio");
    assert_eq!(VERSION, "0.1.0");
    assert_eq!(
        FINGERPRINT,
        "23453e69e83f3985e3d86606ed2204afdc5df9d72d4fbeed95c6fe6724b58bf5"
    );
    assert_eq!(COMMANDS.len(), 1);

    let check = lookup("check").unwrap();
    assert_eq!(check.args_type, "CheckArgs");
    assert!(check.idempotent && !check.network && !check.human);
    assert_eq!(
        check.emits,
        &[ResultRef {
            id: "axio.check.result",
            version: "1.0.0",
        }]
    );
    assert_eq!(CheckResult::RESULT_REF, check.emits[0]);

    let result = CheckResult {
        ok: true,
        cases: 18,
        reason: "verified".to_owned(),
        canon: FINGERPRINT.to_owned(),
    };
    assert!(result.ok && result.cases == 18 && result.canon == FINGERPRINT);

    assert_eq!(
        parse(&args(&["check"])),
        Ok(CliAction::Command(CliArgs::Check(CheckArgs {})))
    );
    assert!(matches!(
        parse(&args(&["--help"])),
        Ok(CliAction::Help { command: None, .. })
    ));
    assert!(matches!(
        parse(&args(&["-h"])),
        Ok(CliAction::Help { command: None, .. })
    ));
    assert!(matches!(
        parse(&args(&["check", "--help"])),
        Ok(CliAction::Help {
            command: Some("check"),
            ..
        })
    ));
    assert_eq!(
        parse(&args(&["--version"])),
        Ok(CliAction::Version { version: "0.1.0" })
    );

    assert!(parse(&args(&[])).is_err());
    assert!(parse(&args(&["unknown"])).is_err());
    assert!(parse(&args(&["check", "extra"])).is_err());
    assert!(parse(&args(&["check", "--human"])).is_err());

    assert!(INVOCATION_SCHEMA_JSON.contains("\"CheckArgs\""));
    assert!(command_arg_schema("check").is_some());
    let entry = result_schema("axio.check.result", "1.0.0").unwrap();
    assert_eq!(entry.root_type, "CheckResult");
    assert!(entry.schema_json.contains("\"cases\""));
}
"#;
    compile_and_run_standalone(&source, program);
}
