//! Exercise the generator as an application would.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::Value;
use std::{fs, process::Command};
use tempfile::tempdir;

const SDL: &str = include_str!("tool.graphql");
const GENERATOR: &str = env!("CARGO_BIN_EXE_wesley-cli-rust");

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
    let output = Command::new(GENERATOR).arg(&input).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let source = String::from_utf8(output.stdout).unwrap();
    assert!(!source.contains("parley_vous"));
    fs::write(dir.path().join("generated.rs"), source).unwrap();
    let ir = wesley_core::lower_schema_sdl(&sdl).unwrap();
    let canon = wesley_cli_lowering::lower_ir(&ir).unwrap();
    let fingerprint = wesley_cli_canon::fingerprint_v1(&canon).unwrap();
    let program = r#"
pub mod generated;
use generated::*;
fn main() {
    assert_eq!((TOOL, VERSION), ("sample", "1.2.3"));
    assert_eq!(FINGERPRINT, "DIGEST");
    let check = lookup("check").unwrap();
    assert_eq!(check.args_type, "CheckArgs");
    assert_eq!(check.intent, EXPECTED_INTENT);
    assert!(!check.network && !check.idempotent);
    assert_eq!(check.emits, &[ResultRef { id: "sample.check", version: "2.0.1" }]);
    assert_eq!(parse(&["check".into()]), Some((check, false)));
    assert!(parse(&["check".into(), "--human".into()]).is_none());
    let view = lookup("view").unwrap();
    assert!(view.emits.is_empty() && view.idempotent);
    assert_eq!(parse(&["--humanize".into(), "view".into()]), Some((view, true)));
    assert_eq!(parse(&["view".into(), "--human".into()]), Some((view, true)));
    assert!(parse(&["check".into(), "view".into()]).is_none());
    assert!(parse(&["unknown".into()]).is_none());
    assert!(parse(&[]).is_none());
}
"#
    .replace("DIGEST", &fingerprint)
    .replace("EXPECTED_INTENT", &format!("{intent:?}"));
    fs::write(dir.path().join("main.rs"), program).unwrap();
    let exe = dir.path().join("run");
    assert!(
        Command::new("rustc")
            .current_dir(dir.path())
            .args(["--edition=2024", "-Dwarnings", "main.rs", "-o"])
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );
    assert!(Command::new(exe).status().unwrap().success());
}

#[test]
fn native_generation_is_repeatable_across_stdout_and_files() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("input.graphql");
    let file = dir.path().join("tool.rs");
    fs::write(&input, SDL).unwrap();
    let mut cmd = Command::new(GENERATOR);
    cmd.arg("--parley-vous").arg(&input);
    let stdout = cmd.output().unwrap();
    assert!(
        stdout.status.success(),
        "{}",
        String::from_utf8_lossy(&stdout.stderr)
    );
    let generated = String::from_utf8(stdout.stdout).unwrap();
    assert!(generated.contains("parley_vous::bridge"));
    assert!(generated.contains("ToolDeclaration"));
    assert!(generated.contains("sample.check"));
    let written = cmd.arg("-o").arg(&file).output().unwrap();
    assert!(written.status.success() && written.stdout.is_empty());
    assert_eq!(fs::read_to_string(file).unwrap(), generated);
}

fn refuses(input: &str, message: &str) {
    let dir = tempdir().unwrap();
    let sdl = dir.path().join("tool.graphql");
    let file = dir.path().join("output.rs");
    fs::write(&sdl, input).unwrap();
    fs::write(&file, "prior").unwrap();
    let output = Command::new(GENERATOR)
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
    validate(usage);
    validate(lines.next().unwrap());
    assert!(lines.next().is_none());
}

#[test]
fn malformed_input_preserves_the_old_file() {
    refuses("schema {", "invalid Wesley");
}

#[test]
fn network_commands_are_unsupported() {
    refuses(&SDL.replace("network: false", "network: true"), "network");
}

#[test]
fn undeclared_switch_semantics_are_unsupported() {
    refuses(&SDL.replace("--human", "--other"), "flag");
}
