//! Schema-validated JSON Lines and `--human` prose output formatting for `wesley-cli`.

use std::io::{self, Write};

use serde_json::{Value, json};

use crate::cli::{HelpTopic, OutputFormat, USAGE_CHECK, USAGE_GENERATE, USAGE_MAIN};
use crate::runner::{CheckReport, GenerateReport, RunSummary};

const SCHEMA_ID: &str = "wesley-cli.message";
const SCHEMA_VERSION: &str = "1.0.0";

fn base_event(event: &str, message: &str) -> Value {
    json!({
        "_schema": { "id": SCHEMA_ID, "version": SCHEMA_VERSION },
        "event": event,
        "message": message,
    })
}

fn schema_value() -> Result<Value, io::Error> {
    serde_json::from_str(include_str!("../schemas/message.json"))
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

fn usage_for(topic: HelpTopic) -> &'static str {
    match topic {
        HelpTopic::Main => USAGE_MAIN,
        HelpTopic::Generate => USAGE_GENERATE,
        HelpTopic::Check => USAGE_CHECK,
    }
}

/// Writes help text (and schema in JSON Lines mode) to stdout.
pub(crate) fn emit_help(topic: HelpTopic, format: OutputFormat) -> io::Result<()> {
    let usage = usage_for(topic);
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Human => writeln!(stdout, "{usage}"),
        OutputFormat::JsonLines => {
            writeln!(stdout, "{}", base_event("help", usage))?;
            let mut schema_line = base_event(
                "schema",
                "Wesley CLI output, help, and error message schema",
            );
            schema_line["schema"] = schema_value()?;
            writeln!(stdout, "{schema_line}")
        }
    }
}

/// Writes the message JSON Schema to stdout.
pub(crate) fn emit_schema(format: OutputFormat) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Human => writeln!(stdout, "{}", include_str!("../schemas/message.json")),
        OutputFormat::JsonLines => {
            let mut schema_line = base_event(
                "schema",
                "Wesley CLI output, help, and error message schema",
            );
            schema_line["schema"] = schema_value()?;
            writeln!(stdout, "{schema_line}")
        }
    }
}

/// Writes binary version information to stdout.
pub(crate) fn emit_version(format: OutputFormat) -> io::Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Human => writeln!(stdout, "wesley-cli {version}"),
        OutputFormat::JsonLines => {
            let mut line = base_event("version", &format!("wesley-cli {version}"));
            line["version"] = Value::String(version.to_owned());
            writeln!(stdout, "{line}")
        }
    }
}

/// Writes a successful `generate` event to stdout.
pub(crate) fn emit_generated(report: &GenerateReport, format: OutputFormat) -> io::Result<()> {
    let summary = &report.summary;
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Human => writeln!(
            stdout,
            "generated {} outputs ({}) into {}",
            summary.target.as_str(),
            report.outputs.join(", "),
            summary.out_dir.display()
        ),
        OutputFormat::JsonLines => {
            let mut line = base_event(
                "generated",
                &format!(
                    "generated {} target into {}",
                    summary.target.as_str(),
                    summary.out_dir.display()
                ),
            );
            populate_common_fields(&mut line, summary);
            line["outputs"] = Value::Array(
                report
                    .outputs
                    .iter()
                    .map(|path| Value::String(path.clone()))
                    .collect(),
            );
            writeln!(stdout, "{line}")
        }
    }
}

/// Writes a successful `check` event to stdout.
pub(crate) fn emit_checked(report: &CheckReport, format: OutputFormat) -> io::Result<()> {
    let summary = &report.summary;
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Human => writeln!(
            stdout,
            "verified {} outputs in {} are up to date",
            summary.target.as_str(),
            summary.out_dir.display()
        ),
        OutputFormat::JsonLines => {
            let mut line = base_event(
                "checked",
                &format!(
                    "verified {} target in {} is up to date",
                    summary.target.as_str(),
                    summary.out_dir.display()
                ),
            );
            populate_common_fields(&mut line, summary);
            writeln!(stdout, "{line}")
        }
    }
}

/// Writes an error diagnostic to stderr.
pub(crate) fn emit_error(message: &str, format: OutputFormat) {
    let mut stderr = io::stderr().lock();
    let _ = match format {
        OutputFormat::Human => writeln!(stderr, "error: {message}"),
        OutputFormat::JsonLines => writeln!(stderr, "{}", base_event("error", message)),
    };
}

fn populate_common_fields(line: &mut Value, summary: &RunSummary) {
    line["target"] = Value::String(summary.target.as_str().to_owned());
    line["outDir"] = Value::String(summary.out_dir.display().to_string());
    line["canonFingerprint"] = Value::String(summary.canon_fingerprint.clone());
    line["sourceDigest"] = Value::String(summary.source_digest.clone());
    line["modes"] = json!({
        "parleyVous": summary.parley_vous,
        "zod": summary.zod,
    });
}
