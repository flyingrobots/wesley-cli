//! Compile fresh generated bindings in the fixture.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use wesley_cli_rust::{Target, generate};

const RICH_SDL: &str = r#"
schema @cliTool(name: "gh-wait", version: "0.3.0", intent: "Wait on GitHub checks") {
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

enum WaitMode {
  ALL
  REQUIRED
}

input PrWaitArgs @cliCommand(
  name: "pr.wait"
  intent: "Wait for pull request checks"
  idempotent: true
  network: true
  emits: ["WaitResult"]
) {
  pr: Int! @pos(index: 0)
  checks: [String!] @pos(index: 1, rest: true)
  repo: String @flag(name: "--repo", short: "-R")
  mode: WaitMode! = REQUIRED @flag(name: "--mode", short: "-m")
  interval: Int! = 15 @flag(name: "--interval")
}

input RunWaitArgs @cliCommand(
  name: "run.wait"
  intent: "Wait for a workflow run"
  idempotent: true
  network: true
) {
  runId: Int! @pos(index: 0)
  repo: String @flag(name: "--repo", short: "-R")
}

type WaitResult @cliResult(id: "gh-wait.pr.result", version: "1.0.0") {
  passed: Boolean!
}
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=../tool.graphql");
    println!("cargo::rerun-if-changed=../../../../examples/gh-wait/rust/cli.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR")?);

    let module = generate(include_str!("../tool.graphql"), Target::ParleyVous)?;
    std::fs::write(out.join("bindings.rs"), module)?;

    let rich = generate(RICH_SDL, Target::ParleyVous)?;
    std::fs::write(out.join("rich_bindings.rs"), rich)?;

    let rich_standalone = generate(RICH_SDL, Target::Standalone)?;
    // Strip the crate/module-level inner attribute so `include!` inside `pub mod` compiles.
    let rich_standalone = rich_standalone
        .lines()
        .filter(|line| !line.starts_with("#!["))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(out.join("rich_standalone_bindings.rs"), rich_standalone)?;
    Ok(())
}
