//! Dependency-free TypeScript base emitter for `wesley.cli.canon/v1` (RFC 0001 §6).

mod parley_emit;
mod parser_emit;
mod provenance;
mod schemas_emit;
mod types_emit;
mod usage_emit;
mod zod_emit;

use parley_emit::emit_parley_ts;
use parser_emit::emit_parser_ts;
pub use provenance::{
    PROVENANCE_MANIFEST_FILENAME, PROVENANCE_MANIFEST_VERSION, ProvenanceEmitter,
    ProvenanceManifest, ProvenanceMetadata, ProvenanceModes, ProvenanceOutputEntry, check_dir,
    emit_provenance_manifest, emit_provenance_manifest_json, emit_to_dir,
    write_typescript_bundle_atomic,
};
use schemas_emit::emit_schemas_ts;
use thiserror::Error;
use types_emit::{emit_types_ts, validate_ts_type_names};
use wesley_cli_canon::{CanonError, CanonV1, validate_canon};
use wesley_cli_schema::SchemaError;
use zod_emit::emit_zod_ts;

/// Options controlling optional target integrations for TypeScript emission.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TypeScriptEmitOptions {
    /// Emit optional `cli.zod.ts` strict runtime validators (RFC 0001 §7.1).
    pub zod: bool,
    /// Emit `cli.parley.ts` binding `ParseResult` and `resultSchemas` to `parley-vous/write`
    /// (RFC 0001 §7.2). Base files remain byte-identical regardless of this flag.
    pub parley_vous: bool,
}

/// Generated dependency-free ESM TypeScript files for a `wesley.cli.canon/v1` contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeScriptBundle {
    /// `cli.types.ts`: Named command argument/result types, `CliArgs`, `CliAction`,
    /// `CliDiagnostic`, `CliError`, and `ParseResult`.
    pub types_ts: String,
    /// `cli.parser.ts`: Pure `parseCli` and `renderUsage` implementation with zero runtime dependencies.
    pub parser_ts: String,
    /// `cli.schemas.ts`: Static Draft 2020-12 JSON Schema objects wrapping `wesley-cli-schema`.
    pub schemas_ts: String,
    /// `cli.zod.ts`: Optional strict, noncoercing Zod v4 validators (RFC 0001 §7.1).
    pub zod_ts: Option<String>,
    /// Optional `cli.parley.ts` adapter emitted when `--parley-vous` is enabled (RFC 0001 §7.2).
    pub parley_ts: Option<String>,
}

/// Errors produced during TypeScript base emission.
#[derive(Debug, Error)]
pub enum TypeScriptEmitError {
    /// The input `CanonV1` artifact failed validation.
    #[error("invalid canon artifact: {0}")]
    InvalidCanon(#[from] CanonError),
    /// Shared JSON Schema emission failed.
    #[error("schema emission failed: {0}")]
    Schema(#[from] SchemaError),
    /// JSON literal serialization failed.
    #[error("serialization failed: {0}")]
    Serialize(#[from] serde_json::Error),
    /// Filesystem staging or publication failed.
    #[error("filesystem operation failed: {0}")]
    Io(#[from] std::io::Error),
    /// Provenance metadata or manifest verification failed.
    #[error("invalid provenance metadata: {0}")]
    InvalidProvenance(String),
    /// A Canon type or command argument type name cannot be emitted safely in TypeScript.
    #[error("invalid TypeScript type name `{name}`: {reason}")]
    InvalidTypeName {
        /// The offending type name from the Canon contract.
        name: String,
        /// Why the name is rejected.
        reason: &'static str,
    },
}

/// Emits strict, dependency-free ESM TypeScript (`cli.types.ts`, `cli.parser.ts`,
/// `cli.schemas.ts`) for a validated `wesley.cli.canon/v1` contract.
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if `canon` fails [`wesley_cli_canon::validate_canon`],
/// a type name collides with TypeScript keywords or built-in exports,
/// schema emission fails, or literal serialization fails.
pub fn emit_typescript(canon: &CanonV1) -> Result<TypeScriptBundle, TypeScriptEmitError> {
    emit_typescript_with_options(canon, TypeScriptEmitOptions::default())
}

/// Emits strict ESM TypeScript (`cli.types.ts`, `cli.parser.ts`, `cli.schemas.ts`, and
/// optional `cli.zod.ts` / `cli.parley.ts`) for a validated `wesley.cli.canon/v1` contract.
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if `canon` fails [`wesley_cli_canon::validate_canon`],
/// a type name collides with TypeScript keywords or built-in exports,
/// schema emission fails, or literal serialization fails.
pub fn emit_typescript_with_options(
    canon: &CanonV1,
    options: TypeScriptEmitOptions,
) -> Result<TypeScriptBundle, TypeScriptEmitError> {
    let normalized = validate_canon(canon)?;
    validate_ts_type_names(&normalized)?;
    let types_ts = emit_types_ts(&normalized);
    let parser_ts = emit_parser_ts(&normalized)?;
    let schemas_ts = emit_schemas_ts(&normalized)?;
    let zod_ts = if options.zod {
        Some(emit_zod_ts(&normalized)?)
    } else {
        None
    };
    let parley_ts = if options.parley_vous {
        Some(emit_parley_ts(&normalized)?)
    } else {
        None
    };

    Ok(TypeScriptBundle {
        types_ts,
        parser_ts,
        schemas_ts,
        zod_ts,
        parley_ts,
    })
}
