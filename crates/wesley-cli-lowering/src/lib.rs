//! Semantic lowering from Wesley L1 IR (`wesley_ir::WesleyIR`) to
//! `wesley.cli.canon/v1` (`wesley_cli_canon::CanonV1`) under `cli/v1`.
//!
//! Implements RFC 0001 §2.2 and §3.

#![forbid(unsafe_code)]

mod error;

pub use error::LoweringError;
use wesley_cli_canon::CanonV1;
use wesley_ir::WesleyIR;

/// Lowers a [`WesleyIR`] document into a validated [`CanonV1`] artifact under
/// the `cli/v1` semantic profile.
///
/// # Errors
///
/// Returns [`LoweringError`] if any `cli/v1` admission, directive, type,
/// default, or referential invariant is violated.
///
/// # Panics
///
/// This function does not intentionally panic.
pub fn lower_ir(_ir: &WesleyIR) -> Result<CanonV1, LoweringError> {
    Err(LoweringError::NotImplemented)
}
