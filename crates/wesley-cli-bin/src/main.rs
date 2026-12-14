//! Unified `wesley-cli` executable for multi-target generation and offline drift checking.
#![forbid(unsafe_code)]
#![deny(clippy::arithmetic_side_effects)]

mod cli;
mod output;
mod runner;

use std::process::ExitCode;

use crate::cli::{Command, OutputFormat, extract_output_format, parse_args};
use crate::output::{
    emit_checked, emit_error, emit_generated, emit_help, emit_schema, emit_version,
};
use crate::runner::{run_check, run_generate};

fn main() -> ExitCode {
    let raw_args: Vec<_> = std::env::args_os().skip(1).collect();
    let (args, format) = extract_output_format(raw_args);
    match dispatch(&args, format) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            emit_error(&message, format);
            ExitCode::FAILURE
        }
    }
}

fn dispatch(args: &[std::ffi::OsString], format: OutputFormat) -> Result<(), String> {
    let command = parse_args(args).map_err(|err| err.to_string())?;
    match command {
        Command::Help(topic) => emit_help(topic, format).map_err(|err| err.to_string()),
        Command::Schema => emit_schema(format).map_err(|err| err.to_string()),
        Command::Version => emit_version(format).map_err(|err| err.to_string()),
        Command::Generate(opts) => {
            let report = run_generate(&opts).map_err(|err| err.to_string())?;
            emit_generated(&report, format).map_err(|err| err.to_string())
        }
        Command::Check(opts) => {
            let report = run_check(&opts).map_err(|err| err.to_string())?;
            emit_checked(&report, format).map_err(|err| err.to_string())
        }
    }
}
