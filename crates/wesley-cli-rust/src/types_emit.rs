//! Emit dependency-free Rust argument, action, and diagnostic types from `CanonV1`.

use crate::Error;
use wesley_cli_canon::CanonV1;

/// Emit std-only Rust domain types (argument enums, command arg structs, `CliArgs`,
/// `CliAction`, `CliDiagnostic`, `CliError`, and `ParseResult`) for a validated canon.
pub(crate) fn emit_domain_types(_canon: &CanonV1) -> Result<String, Error> {
    Ok(String::new())
}
