//! Shared JSON Schema Draft 2020-12 emitter for `wesley.cli.canon/v1` (RFC 0001 §6.1).

mod args;
mod results;

use args::{build_command_args_schema, build_invocation_schema};
use results::build_result_schema;
use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;
use wesley_cli_canon::{CanonError, CanonV1, EnumDef, ObjectDef, TypeDef, validate_canon};

/// JSON Schema Draft 2020-12 meta-schema URI.
pub const DRAFT_2020_12_SCHEMA: &str = "https://json-schema.org/draft/2020-12/schema";

/// Emitted Draft 2020-12 JSON Schemas for a validated `wesley.cli.canon/v1` contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaBundle {
    /// Per-command normalized argument schemas, keyed by canonical dotted command ID.
    pub commands: BTreeMap<String, Value>,
    /// Closed tagged invocation union schema (`oneOf` keyed by `command`).
    pub invocation: Value,
    /// Declared result payload schemas paired with `(id, version, root_type)`, sorted by `id`.
    pub results: Vec<ResultSchema>,
}

/// A declared result payload schema paired with its Canon identity metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultSchema {
    /// Result identifier.
    pub id: String,
    /// Strict SemVer 2.0.0 version.
    pub version: String,
    /// GraphQL output object type name.
    pub root_type: String,
    /// Closed Draft 2020-12 JSON Schema for the result payload.
    pub schema: Value,
}

/// Errors produced during JSON Schema emission.
#[derive(Debug, Error)]
pub enum SchemaError {
    /// The input `CanonV1` artifact failed validation.
    #[error("invalid canon artifact: {0}")]
    InvalidCanon(#[from] CanonError),
    /// An unsupported scalar name was encountered.
    #[error("unsupported scalar `{name}`")]
    UnsupportedScalar {
        /// The unsupported scalar name.
        name: String,
    },
    /// A referenced type name could not be resolved.
    #[error("unresolved type `{name}`")]
    UnresolvedType {
        /// The unresolved type name.
        name: String,
    },
}

/// Emits Draft 2020-12 JSON Schemas for all commands, the invocation union, and
/// all declared results of a `wesley.cli.canon/v1` contract.
///
/// # Errors
///
/// Returns [`SchemaError`] if `canon` fails [`wesley_cli_canon::validate_canon`]
/// or contains an unsupported construct.
pub fn emit_schemas(canon: &CanonV1) -> Result<SchemaBundle, SchemaError> {
    let normalized = validate_canon(canon)?;

    let mut enums: BTreeMap<String, &EnumDef> = BTreeMap::new();
    let mut objects: BTreeMap<String, &ObjectDef> = BTreeMap::new();
    for ty in &normalized.types {
        match ty {
            TypeDef::Enum(def) => {
                enums.insert(def.name.clone(), def);
            }
            TypeDef::Object(def) => {
                objects.insert(def.name.clone(), def);
            }
        }
    }

    let mut commands = BTreeMap::new();
    for cmd in &normalized.commands {
        let schema = build_command_args_schema(cmd, &enums, true)?;
        commands.insert(cmd.id.clone(), schema);
    }

    let invocation = build_invocation_schema(&normalized.commands, &enums)?;

    let mut results = Vec::with_capacity(normalized.results.len());
    for res in &normalized.results {
        results.push(build_result_schema(res, &enums, &objects)?);
    }

    Ok(SchemaBundle {
        commands,
        invocation,
        results,
    })
}
