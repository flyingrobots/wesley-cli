//! Deterministic provenance manifest emission and fail-closed atomic directory staging
//! (`wesley-cli-rust`, RFC 0001 §8.2).

use std::path::Path;

use serde::{Deserialize, Serialize};
use wesley_cli_canon::CanonV1;

use crate::{Error, Target};

/// Output filename for the Rust provenance manifest.
pub const PROVENANCE_MANIFEST_FILENAME: &str = "cli.provenance.json";

/// Schema version identifier for [`RustProvenanceManifest`].
pub const PROVENANCE_MANIFEST_VERSION: &str = "wesley.cli.rust.provenance/v1";

/// Output filename for the emitted Rust CLI module.
pub const RUST_MODULE_FILENAME: &str = "cli.rs";

/// Optional upstream provenance digests attached to a Rust emission run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustProvenanceMetadata {
    /// Optional lowercase SHA-256 hex digest of the raw source input (e.g. GraphQL SDL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_digest: Option<String>,
    /// Optional lowercase SHA-256 hex digest of the Wesley L1 IR input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub l1_digest: Option<String>,
    /// Optional lowercase SHA-256 hex digest of the conformance corpus manifest/suite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpus_digest: Option<String>,
}

/// Emitter identity recorded in [`RustProvenanceManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustProvenanceEmitter {
    /// Crate/emitter name (`wesley-cli-rust`).
    pub name: String,
    /// Crate version (`CARGO_PKG_VERSION`).
    pub version: String,
}

/// Target mode flags recorded in [`RustProvenanceManifest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustProvenanceModes {
    /// Whether `--parley-vous` target mode was selected.
    pub parley_vous: bool,
}

/// Content-addressed inventory entry for a single emitted Rust artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustProvenanceOutputEntry {
    /// Normalized relative output path (e.g. `cli.rs`).
    pub path: String,
    /// Lowercase SHA-256 hex digest of the exact UTF-8 LF output bytes.
    pub sha256: String,
    /// Exact byte length of the emitted file.
    pub bytes: u64,
}

/// Deterministic provenance manifest for `wesley-cli-rust` outputs (RFC 0001 §8.2).
///
/// The manifest excludes its own self-digest from `outputs`, contains no wall-clock timestamps,
/// and records only canonical semantic identities, optional upstream digests, emitter identity,
/// mode flags, and sorted relative output entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustProvenanceManifest {
    /// Version identifier of this provenance manifest schema.
    pub manifest_version: String,
    /// Canonical CLI IR format identifier (`wesley.cli.canon/v1`).
    pub format: String,
    /// Supported CLI semantic profile (`cli/v1`).
    pub profile: String,
    /// JCS-canonicalized `wesley.cli.canon/v1` fingerprint (`fingerprint_v1`).
    pub canon_fingerprint: String,
    /// Optional lowercase SHA-256 hex digest of the raw source input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_digest: Option<String>,
    /// Optional lowercase SHA-256 hex digest of the Wesley L1 IR input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub l1_digest: Option<String>,
    /// Optional lowercase SHA-256 hex digest of the conformance corpus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpus_digest: Option<String>,
    /// Emitter name and crate version.
    pub emitter: RustProvenanceEmitter,
    /// Active target mode flags.
    pub modes: RustProvenanceModes,
    /// Lexicographically sorted relative output files with SHA-256 digests and byte counts.
    pub outputs: Vec<RustProvenanceOutputEntry>,
}

/// Builds a deterministic [`RustProvenanceManifest`] for an emitted Rust module.
///
/// # Errors
///
/// Returns [`Error`] if `canon` fails validation or `metadata` contains a malformed SHA-256 digest.
pub fn emit_provenance_manifest(
    _canon: &CanonV1,
    _target: Target,
    _module_source: &str,
    _metadata: &RustProvenanceMetadata,
) -> Result<RustProvenanceManifest, Error> {
    Err(Error::InvalidProvenance(
        "emit_provenance_manifest is not implemented".to_owned(),
    ))
}

/// Builds and serializes a deterministic [`RustProvenanceManifest`] as pretty UTF-8 LF JSON.
///
/// # Errors
///
/// Returns [`Error`] if [`emit_provenance_manifest`] or JSON serialization fails.
pub fn emit_provenance_manifest_json(
    _canon: &CanonV1,
    _target: Target,
    _module_source: &str,
    _metadata: &RustProvenanceMetadata,
) -> Result<String, Error> {
    Err(Error::InvalidProvenance(
        "emit_provenance_manifest_json is not implemented".to_owned(),
    ))
}

/// Validates and atomically stages the emitted Rust module and [`RustProvenanceManifest`] into
/// `out_dir`.
///
/// Fails closed before touching `out_dir` if the manifest contains invalid digests, path traversal,
/// unsorted/duplicate paths, or an inventory mismatch against `module_source`. Stale-file cleanup
/// is strictly limited to relative paths owned by a previous verified `cli.provenance.json` in
/// `out_dir`.
///
/// # Errors
///
/// Returns [`Error`] if manifest verification or filesystem staging fails.
pub fn write_rust_outputs_atomic(
    _out_dir: &Path,
    _module_source: &str,
    _manifest: &RustProvenanceManifest,
) -> Result<(), Error> {
    Err(Error::InvalidProvenance(
        "write_rust_outputs_atomic is not implemented".to_owned(),
    ))
}

/// Validates `canon`, emits the Rust module and [`RustProvenanceManifest`], and atomically writes
/// all outputs into `out_dir`.
///
/// Fails closed with zero partial files written if `canon` or `metadata` is invalid.
///
/// # Errors
///
/// Returns [`Error`] if Canon validation, Rust emission, provenance validation, or atomic
/// directory staging fails.
pub fn emit_to_dir(
    _canon: &CanonV1,
    _target: Target,
    _out_dir: &Path,
    _metadata: &RustProvenanceMetadata,
) -> Result<RustProvenanceManifest, Error> {
    Err(Error::InvalidProvenance(
        "emit_to_dir is not implemented".to_owned(),
    ))
}
