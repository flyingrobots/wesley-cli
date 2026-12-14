//! Compile fresh generated bindings in the fixture.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use wesley_cli_rust::{Target, generate};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=../tool.graphql");
    let module = generate(include_str!("../tool.graphql"), Target::ParleyVous)?;
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(out.join("bindings.rs"), module)?;
    Ok(())
}
