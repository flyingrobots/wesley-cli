//! Command-line argument parsing and fail-closed flag validation for `wesley-cli`.

use std::ffi::OsString;
use std::path::PathBuf;

use thiserror::Error;

/// Top-level usage synopsis for `wesley-cli`.
pub(crate) const USAGE_MAIN: &str = "\
Usage:
  wesley-cli generate <SCHEMA.graphql> --target <rust|typescript> [--parley-vous] [--zod] --out-dir <DIR> [--human|--humanize]
  wesley-cli check    <SCHEMA.graphql> --target <rust|typescript> [--parley-vous] [--zod] --out-dir <DIR> [--human|--humanize]
  wesley-cli --help | -h | --version | -V | --schema";

/// Usage synopsis for `wesley-cli generate`.
pub(crate) const USAGE_GENERATE: &str = "\
Usage: wesley-cli generate <SCHEMA.graphql> --target <rust|typescript> [--parley-vous] [--zod] --out-dir <DIR> [--human|--humanize]
Lowers <SCHEMA.graphql> once to wesley.cli.canon/v1 and atomically writes target outputs and cli.provenance.json into <DIR>.";

/// Usage synopsis for `wesley-cli check`.
pub(crate) const USAGE_CHECK: &str = "\
Usage: wesley-cli check <SCHEMA.graphql> --target <rust|typescript> [--parley-vous] [--zod] --out-dir <DIR> [--human|--humanize]
Re-generates in memory and verifies <DIR> matches fresh output and cli.provenance.json without mutating any file.";

/// Output format selected by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputFormat {
    /// Default JSON Lines contract (`wesley-cli.message` v1.0.0).
    JsonLines,
    /// Opt-in human-readable prose (`--human` / `--humanize`).
    Human,
}

/// Help topic requested via `--help` / `-h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelpTopic {
    /// Top-level help.
    Main,
    /// `wesley-cli generate --help`.
    Generate,
    /// `wesley-cli check --help`.
    Check,
}

/// Target language backend selected by `--target`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetKind {
    /// Rust backend (`wesley-cli-rust`).
    Rust,
    /// TypeScript backend (`wesley-cli-typescript`).
    TypeScript,
}

impl TargetKind {
    /// Canonical lowercase CLI name for this target.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::TypeScript => "typescript",
        }
    }
}

/// Validated arguments shared by `generate` and `check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunOptions {
    /// Path to the input GraphQL SDL schema file.
    pub(crate) schema_path: PathBuf,
    /// Selected target backend.
    pub(crate) target: TargetKind,
    /// Output directory for generated artifacts and `cli.provenance.json`.
    pub(crate) out_dir: PathBuf,
    /// Whether `--parley-vous` mode is enabled.
    pub(crate) parley_vous: bool,
    /// Whether `--zod` mode is enabled (TypeScript only).
    pub(crate) zod: bool,
}

/// Validated top-level CLI command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    /// Print help text (and message schema in JSON Lines mode).
    Help(HelpTopic),
    /// Print message JSON Schema.
    Schema,
    /// Print binary version.
    Version,
    /// Generate target files and provenance manifest into `--out-dir`.
    Generate(RunOptions),
    /// Verify `--out-dir` matches fresh generation without mutating disk.
    Check(RunOptions),
}

/// Errors returned by fail-closed CLI argument parsing.
#[derive(Debug, Error)]
pub(crate) enum CliParseError {
    /// No subcommand or top-level flag was provided.
    #[error("missing subcommand; expected `generate` or `check` (try `--help`)")]
    MissingSubcommand,
    /// An unrecognized subcommand or top-level argument was provided.
    #[error("unknown subcommand `{0}`; expected `generate` or `check` (try `--help`)")]
    UnknownSubcommand(String),
    /// An unrecognized flag was provided.
    #[error("unknown flag `{0}` (try `--help`)")]
    UnknownFlag(String),
    /// A value-bearing option was missing its value.
    #[error("flag `{0}` requires a value")]
    MissingFlagValue(&'static str),
    /// A single-value option was specified more than once.
    #[error("duplicate flag `{0}`")]
    DuplicateFlag(&'static str),
    /// `--target` was given an unsupported value.
    #[error("unsupported --target `{0}`: expected `rust` or `typescript`")]
    UnsupportedTarget(String),
    /// `--target` was omitted.
    #[error("missing required flag `--target <rust|typescript>`")]
    MissingTarget,
    /// `--out-dir` was omitted.
    #[error("missing required flag `--out-dir <DIR>`")]
    MissingOutDir,
    /// The positional schema path was omitted.
    #[error("missing required positional argument `<SCHEMA.graphql>`")]
    MissingSchemaPath,
    /// More than one positional argument was supplied.
    #[error("unexpected extra positional argument `{0}`")]
    UnexpectedPositional(String),
    /// `--zod` was combined with `--target rust`.
    #[error(
        "unsupported flag combination: `--zod` is only supported with `--target typescript`, not `--target rust`"
    )]
    ZodUnsupportedForRust,
    /// Extra arguments were supplied alongside `--help`, `--version`, or `--schema`.
    #[error("unexpected argument `{0}`")]
    UnexpectedArgument(String),
}

/// Extracts `--human` / `--humanize` from `raw_args` and returns the remaining arguments alongside
/// the chosen [`OutputFormat`].
pub(crate) fn extract_output_format(raw_args: Vec<OsString>) -> (Vec<OsString>, OutputFormat) {
    let mut format = OutputFormat::JsonLines;
    let mut remaining = Vec::with_capacity(raw_args.len());
    let mut after_double_dash = false;
    for arg in raw_args {
        if !after_double_dash {
            if arg == "--" {
                after_double_dash = true;
                remaining.push(arg);
                continue;
            }
            if arg == "--human" || arg == "--humanize" {
                format = OutputFormat::Human;
                continue;
            }
        }
        remaining.push(arg);
    }
    (remaining, format)
}

/// Parses and validates CLI arguments fail-closed before any lowering or filesystem I/O.
pub(crate) fn parse_args(args: &[OsString]) -> Result<Command, CliParseError> {
    let Some((first, rest)) = args.split_first() else {
        return Err(CliParseError::MissingSubcommand);
    };
    let first_str = first.to_string_lossy();
    match first_str.as_ref() {
        "--help" | "-h" => {
            if let Some(extra) = rest.first() {
                return Err(CliParseError::UnexpectedArgument(
                    extra.to_string_lossy().into_owned(),
                ));
            }
            Ok(Command::Help(HelpTopic::Main))
        }
        "--version" | "-V" => {
            if let Some(extra) = rest.first() {
                return Err(CliParseError::UnexpectedArgument(
                    extra.to_string_lossy().into_owned(),
                ));
            }
            Ok(Command::Version)
        }
        "--schema" => {
            if let Some(extra) = rest.first() {
                return Err(CliParseError::UnexpectedArgument(
                    extra.to_string_lossy().into_owned(),
                ));
            }
            Ok(Command::Schema)
        }
        "generate" => parse_subcommand(rest, HelpTopic::Generate, Command::Generate),
        "check" => parse_subcommand(rest, HelpTopic::Check, Command::Check),
        other => Err(CliParseError::UnknownSubcommand(other.to_owned())),
    }
}

fn parse_subcommand(
    args: &[OsString],
    help_topic: HelpTopic,
    build: fn(RunOptions) -> Command,
) -> Result<Command, CliParseError> {
    let mut schema_path: Option<PathBuf> = None;
    let mut target: Option<TargetKind> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut parley_vous = false;
    let mut zod = false;
    let mut after_double_dash = false;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if after_double_dash {
            assign_schema_path(&mut schema_path, arg)?;
            continue;
        }
        if arg == "--" {
            after_double_dash = true;
            continue;
        }
        if arg == "--help" || arg == "-h" {
            return Ok(Command::Help(help_topic));
        }

        if let Some(text) = arg.to_str() {
            if text == "--parley-vous" {
                parley_vous = true;
                continue;
            }
            if text == "--zod" {
                zod = true;
                continue;
            }
            if text == "--target" {
                let value = next_flag_value(&mut iter, "--target")?;
                let parsed = parse_target(&value.to_string_lossy())?;
                assign_unique(&mut target, parsed, "--target")?;
                continue;
            }
            if let Some(value) = text.strip_prefix("--target=") {
                if value.is_empty() {
                    return Err(CliParseError::MissingFlagValue("--target"));
                }
                let parsed = parse_target(value)?;
                assign_unique(&mut target, parsed, "--target")?;
                continue;
            }
            if text == "--out-dir" {
                let value = next_flag_value(&mut iter, "--out-dir")?;
                assign_unique(&mut out_dir, PathBuf::from(value), "--out-dir")?;
                continue;
            }
            if let Some(value) = text.strip_prefix("--out-dir=") {
                if value.is_empty() {
                    return Err(CliParseError::MissingFlagValue("--out-dir"));
                }
                assign_unique(&mut out_dir, PathBuf::from(value), "--out-dir")?;
                continue;
            }
            if text.starts_with('-') {
                return Err(CliParseError::UnknownFlag(text.to_owned()));
            }
        } else if arg.as_encoded_bytes().starts_with(b"-") {
            return Err(CliParseError::UnknownFlag(
                arg.to_string_lossy().into_owned(),
            ));
        }

        assign_schema_path(&mut schema_path, arg)?;
    }

    let target = target.ok_or(CliParseError::MissingTarget)?;
    if zod && target == TargetKind::Rust {
        return Err(CliParseError::ZodUnsupportedForRust);
    }
    let out_dir = out_dir.ok_or(CliParseError::MissingOutDir)?;
    let schema_path = schema_path.ok_or(CliParseError::MissingSchemaPath)?;

    Ok(build(RunOptions {
        schema_path,
        target,
        out_dir,
        parley_vous,
        zod,
    }))
}

fn next_flag_value<'a>(
    iter: &mut std::slice::Iter<'a, OsString>,
    flag: &'static str,
) -> Result<&'a OsString, CliParseError> {
    let value = iter.next().ok_or(CliParseError::MissingFlagValue(flag))?;
    if value.is_empty() || value.as_encoded_bytes().starts_with(b"-") {
        return Err(CliParseError::MissingFlagValue(flag));
    }
    Ok(value)
}

fn assign_unique<T>(
    slot: &mut Option<T>,
    value: T,
    flag: &'static str,
) -> Result<(), CliParseError> {
    if slot.is_some() {
        return Err(CliParseError::DuplicateFlag(flag));
    }
    *slot = Some(value);
    Ok(())
}

fn assign_schema_path(slot: &mut Option<PathBuf>, arg: &OsString) -> Result<(), CliParseError> {
    if slot.is_some() {
        return Err(CliParseError::UnexpectedPositional(
            arg.to_string_lossy().into_owned(),
        ));
    }
    *slot = Some(PathBuf::from(arg));
    Ok(())
}

fn parse_target(raw: &str) -> Result<TargetKind, CliParseError> {
    match raw {
        "rust" => Ok(TargetKind::Rust),
        "typescript" => Ok(TargetKind::TypeScript),
        other => Err(CliParseError::UnsupportedTarget(other.to_owned())),
    }
}
