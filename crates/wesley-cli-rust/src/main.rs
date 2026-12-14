//! Generate one Rust module from a Wesley declaration.
#![forbid(unsafe_code)]
#![deny(clippy::arithmetic_side_effects)]

use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use wesley_cli_rust::{Target, generate};

const USAGE: &str = "Emit one JSON source event on stdout. Use --human or --humanize for raw Rust on stdout, or -o FILE for raw Rust in FILE. Usage: wesley-cli-rust [--parley-vous] INPUT.graphql [-o FILE] [--human|--humanize] | --help | --schema";

fn message(event: &str, text: &str) -> Value {
    json!({"event":event, "message":text,
           "_schema":{"id":"wesley-cli-rust.message","version":"1.0.0"}})
}

fn discovery(help: bool, human: bool) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    if help && human {
        return writeln!(stdout, "{USAGE}");
    }
    if help {
        writeln!(stdout, "{}", message("help", USAGE))?;
    }
    let mut line = message("schema", "Generator source, help and diagnostics");
    line["schema"] = serde_json::from_str(include_str!("../schemas/message.json"))?;
    writeln!(stdout, "{line}")
}

fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let human = args
        .iter()
        .any(|arg| arg == "--human" || arg == "--humanize");
    args.retain(|arg| arg != "--human" && arg != "--humanize");
    match run(&args, human) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let text = if human {
                error.to_string()
            } else {
                message("error", &error.to_string()).to_string()
            };
            let _ = writeln!(io::stderr().lock(), "{text}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[std::ffi::OsString], human: bool) -> Result<(), Box<dyn std::error::Error>> {
    match args {
        [arg] if arg == "--help" || arg == "-h" => return Ok(discovery(true, human)?),
        [arg] if arg == "--schema" => return Ok(discovery(false, human)?),
        _ => {}
    }
    let mut input = None;
    let mut output = None;
    let mut target = Target::Standalone;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.to_str() {
            Some("--parley-vous") if target == Target::Standalone => target = Target::ParleyVous,
            Some("-o" | "--output") if output.is_none() => {
                let file = words.next().ok_or(USAGE)?;
                if file.as_encoded_bytes().starts_with(b"-") {
                    return Err(USAGE.into());
                }
                output = Some(Path::new(file));
            }
            _ if input.is_none() && !word.as_encoded_bytes().starts_with(b"-") => {
                input = Some(Path::new(word));
            }
            _ => return Err(USAGE.into()),
        }
    }
    let input = input.ok_or(USAGE)?;
    let source = generate(&std::fs::read_to_string(input)?, target)?;
    if let Some(file) = output {
        if file.exists() && input.canonicalize()? == file.canonicalize()? {
            return Err("output would replace the declaration".into());
        }
        let mut pending = tempfile::NamedTempFile::new_in(file.parent().ok_or(USAGE)?)?;
        pending.write_all(source.as_bytes())?;
        pending.persist(file).map_err(|error| error.error)?;
    } else {
        let mut stdout = io::stdout().lock();
        if human {
            stdout.write_all(source.as_bytes())?;
        } else {
            let mut event = message("source", "Generated Rust module");
            event["source"] = Value::String(source);
            writeln!(stdout, "{event}")?;
        }
        stdout.flush()?;
    }
    Ok(())
}
