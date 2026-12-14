//! Deterministic provenance manifest emission and fail-closed atomic directory staging
//! (`wesley-cli-typescript`, RFC 0001 §8.2).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use wesley_cli_canon::{CanonV1, FORMAT_V1, PROFILE_V1, fingerprint_v1, validate_canon};

use crate::{
    TypeScriptBundle, TypeScriptEmitError, TypeScriptEmitOptions, emit_typescript_with_options,
};

/// Output filename for the TypeScript provenance manifest.
pub const PROVENANCE_MANIFEST_FILENAME: &str = "cli.provenance.json";

/// Schema version identifier for [`ProvenanceManifest`].
pub const PROVENANCE_MANIFEST_VERSION: &str = "wesley.cli.typescript.provenance/v1";

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Optional upstream provenance digests attached to a TypeScript emission run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceMetadata {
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

/// Emitter identity recorded in [`ProvenanceManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceEmitter {
    /// Crate/emitter name (`wesley-cli-typescript`).
    pub name: String,
    /// Crate version (`CARGO_PKG_VERSION`).
    pub version: String,
}

/// Optional target mode flags recorded in [`ProvenanceManifest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceModes {
    /// Whether `cli.zod.ts` emission was enabled.
    pub zod: bool,
    /// Whether `cli.parley.ts` emission was enabled.
    pub parley_vous: bool,
}

/// Content-addressed inventory entry for a single emitted TypeScript artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceOutputEntry {
    /// Normalized relative output path (e.g. `cli.types.ts`).
    pub path: String,
    /// Lowercase SHA-256 hex digest of the exact UTF-8 LF output bytes.
    pub sha256: String,
    /// Exact byte length of the emitted file.
    pub bytes: u64,
}

/// Deterministic provenance manifest for `wesley-cli-typescript` outputs (RFC 0001 §8.2).
///
/// The manifest excludes its own self-digest from `outputs`, contains no wall-clock timestamps,
/// and records only canonical semantic identities, optional upstream digests, emitter identity,
/// mode flags, and sorted relative output entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceManifest {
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
    pub emitter: ProvenanceEmitter,
    /// Active optional target mode flags.
    pub modes: ProvenanceModes,
    /// Lexicographically sorted relative output files with SHA-256 digests and byte counts.
    pub outputs: Vec<ProvenanceOutputEntry>,
}

/// Builds a deterministic [`ProvenanceManifest`] for an emitted [`TypeScriptBundle`].
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if `canon` fails validation, `metadata` contains a malformed
/// SHA-256 digest, or `options` disagrees with the optional files present in `bundle`.
pub fn emit_provenance_manifest(
    canon: &CanonV1,
    bundle: &TypeScriptBundle,
    options: TypeScriptEmitOptions,
    metadata: &ProvenanceMetadata,
) -> Result<ProvenanceManifest, TypeScriptEmitError> {
    let normalized = validate_canon(canon)?;
    let canon_fingerprint = fingerprint_v1(&normalized)?;

    if let Some(ref digest) = metadata.source_digest {
        validate_sha256_hex(digest, "sourceDigest")?;
    }
    if let Some(ref digest) = metadata.l1_digest {
        validate_sha256_hex(digest, "l1Digest")?;
    }
    if let Some(ref digest) = metadata.corpus_digest {
        validate_sha256_hex(digest, "corpusDigest")?;
    }

    if options.zod != bundle.zod_ts.is_some() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "options.zod does not match bundle.zod_ts presence".to_owned(),
        ));
    }
    if options.parley_vous != bundle.parley_ts.is_some() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "options.parley_vous does not match bundle.parley_ts presence".to_owned(),
        ));
    }

    let entries = bundle_entries(bundle);
    let mut outputs = Vec::with_capacity(entries.len());
    for (path, content) in entries {
        let bytes = u64::try_from(content.len()).map_err(|_| {
            TypeScriptEmitError::InvalidProvenance(format!(
                "output `{path}` length exceeds u64 range"
            ))
        })?;
        outputs.push(ProvenanceOutputEntry {
            path: path.to_owned(),
            sha256: sha256_hex(content.as_bytes()),
            bytes,
        });
    }

    Ok(ProvenanceManifest {
        manifest_version: PROVENANCE_MANIFEST_VERSION.to_owned(),
        format: FORMAT_V1.to_owned(),
        profile: PROFILE_V1.to_owned(),
        canon_fingerprint,
        source_digest: metadata.source_digest.clone(),
        l1_digest: metadata.l1_digest.clone(),
        corpus_digest: metadata.corpus_digest.clone(),
        emitter: ProvenanceEmitter {
            name: env!("CARGO_PKG_NAME").to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        modes: ProvenanceModes {
            zod: options.zod,
            parley_vous: options.parley_vous,
        },
        outputs,
    })
}

/// Builds and serializes a deterministic [`ProvenanceManifest`] as pretty UTF-8 LF JSON.
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if [`emit_provenance_manifest`] or JSON serialization fails.
pub fn emit_provenance_manifest_json(
    canon: &CanonV1,
    bundle: &TypeScriptBundle,
    options: TypeScriptEmitOptions,
    metadata: &ProvenanceMetadata,
) -> Result<String, TypeScriptEmitError> {
    let manifest = emit_provenance_manifest(canon, bundle, options, metadata)?;
    serialize_provenance_manifest(&manifest)
}

/// Validates and atomically stages a [`TypeScriptBundle`] and [`ProvenanceManifest`] into `dir`.
///
/// Fails closed before touching `dir` if the manifest contains invalid digests, path traversal,
/// unsorted/duplicate paths, or an inventory mismatch against `bundle`. Stale-file cleanup is
/// strictly limited to relative paths owned by a previous verified `cli.provenance.json` in `dir`.
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if manifest verification fails or filesystem staging fails.
pub fn write_typescript_bundle_atomic(
    dir: &Path,
    bundle: &TypeScriptBundle,
    manifest: &ProvenanceManifest,
) -> Result<(), TypeScriptEmitError> {
    verify_manifest_against_bundle(bundle, manifest)?;
    if dir.exists() && !dir.is_dir() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "output destination exists and is not a directory".to_owned(),
        ));
    }
    let manifest_json = serialize_provenance_manifest(manifest)?;
    let entries = bundle_entries(bundle);

    let parent = match dir.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;

    let stage_id = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stage_dir = parent.join(format!(
        ".wesley-cli-ts-stage-{}-{stage_id}",
        std::process::id()
    ));
    if stage_dir.exists() {
        fs::remove_dir_all(&stage_dir)?;
    }

    let stage_result = (|| -> Result<(), TypeScriptEmitError> {
        fs::create_dir_all(&stage_dir)?;
        for (rel_path, content) in &entries {
            fs::write(stage_dir.join(rel_path), content.as_bytes())?;
        }
        fs::write(
            stage_dir.join(PROVENANCE_MANIFEST_FILENAME),
            manifest_json.as_bytes(),
        )?;
        Ok(())
    })();

    if let Err(err) = stage_result {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(err);
    }

    if !dir.exists() {
        if let Err(err) = fs::rename(&stage_dir, dir) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(TypeScriptEmitError::Io(err));
        }
        return Ok(());
    }

    // Existing directory: preserve unrelated user files, clean only stale files owned by a
    // previous verified manifest, and atomically replace each staged file via rename.
    let previous_owned = read_previous_owned_paths(dir);
    let new_owned: BTreeSet<&str> = entries.iter().map(|(path, _)| *path).collect();

    let publish_result = (|| -> Result<(), TypeScriptEmitError> {
        for (rel_path, _) in &entries {
            fs::rename(stage_dir.join(rel_path), dir.join(rel_path))?;
        }
        fs::rename(
            stage_dir.join(PROVENANCE_MANIFEST_FILENAME),
            dir.join(PROVENANCE_MANIFEST_FILENAME),
        )?;
        for old_path in previous_owned {
            if !new_owned.contains(old_path.as_str()) {
                let candidate = dir.join(&old_path);
                if candidate.is_file() {
                    fs::remove_file(candidate)?;
                }
            }
        }
        Ok(())
    })();

    let _ = fs::remove_dir_all(&stage_dir);
    publish_result
}

/// Validates `canon`, emits the full [`TypeScriptBundle`] and [`ProvenanceManifest`], and
/// atomically writes all outputs into `dir`.
///
/// Fails closed with zero partial files written if `canon` or `metadata` is invalid.
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if Canon validation, TypeScript emission, provenance
/// validation, or atomic directory staging fails.
pub fn emit_to_dir(
    canon: &CanonV1,
    dir: &Path,
    options: TypeScriptEmitOptions,
    metadata: &ProvenanceMetadata,
) -> Result<ProvenanceManifest, TypeScriptEmitError> {
    let bundle = emit_typescript_with_options(canon, options)?;
    let manifest = emit_provenance_manifest(canon, &bundle, options, metadata)?;
    write_typescript_bundle_atomic(dir, &bundle, &manifest)?;
    Ok(manifest)
}

/// Verifies offline that `dir` contains up-to-date, untampered TypeScript outputs and a matching
/// [`ProvenanceManifest`] for `(canon, options, metadata)` without mutating any file on disk.
///
/// Fails closed with [`TypeScriptEmitError::InvalidProvenance`] if `cli.provenance.json` or any
/// expected output file is missing, malformed, stale, or tampered, or if an unexpected optional
/// generated file (`cli.zod.ts` or `cli.parley.ts`) is present when disabled. Unrelated files in
/// `dir` are ignored.
///
/// # Errors
///
/// Returns [`TypeScriptEmitError`] if `canon` fails validation, `metadata` contains an invalid
/// digest, or on-disk artifacts drift from the expected deterministic output.
pub fn check_dir(
    canon: &CanonV1,
    dir: &Path,
    options: TypeScriptEmitOptions,
    metadata: &ProvenanceMetadata,
) -> Result<(), TypeScriptEmitError> {
    let bundle = emit_typescript_with_options(canon, options)?;
    let expected_manifest = emit_provenance_manifest(canon, &bundle, options, metadata)?;
    let expected_manifest_json = serialize_provenance_manifest(&expected_manifest)?;

    if dir.exists() && !dir.is_dir() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "output destination exists and is not a directory".to_owned(),
        ));
    }

    let manifest_path = dir.join(PROVENANCE_MANIFEST_FILENAME);
    let raw_manifest = read_expected_file(&manifest_path, PROVENANCE_MANIFEST_FILENAME)?;
    if raw_manifest.contains(&b'\r') {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "stale `{PROVENANCE_MANIFEST_FILENAME}`: contains non-LF line endings"
        )));
    }
    let actual_manifest: ProvenanceManifest =
        serde_json::from_slice(&raw_manifest).map_err(|err| {
            TypeScriptEmitError::InvalidProvenance(format!(
                "invalid `{PROVENANCE_MANIFEST_FILENAME}`: {err}"
            ))
        })?;

    compare_manifests(&actual_manifest, &expected_manifest)?;

    if raw_manifest.as_slice() != expected_manifest_json.as_bytes() {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "stale `{PROVENANCE_MANIFEST_FILENAME}`: serialized manifest bytes differ from canonical output"
        )));
    }

    if !options.zod && dir.join("cli.zod.ts").exists() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "unexpected stale output `cli.zod.ts` present while zod mode is disabled".to_owned(),
        ));
    }
    if !options.parley_vous && dir.join("cli.parley.ts").exists() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "unexpected stale output `cli.parley.ts` present while parley-vous mode is disabled"
                .to_owned(),
        ));
    }

    for expected_entry in &expected_manifest.outputs {
        let file_path = dir.join(&expected_entry.path);
        let disk_bytes = read_expected_file(&file_path, &expected_entry.path)?;
        let actual_bytes = u64::try_from(disk_bytes.len()).map_err(|_| {
            TypeScriptEmitError::InvalidProvenance(format!(
                "output `{}` length exceeds u64 range",
                expected_entry.path
            ))
        })?;
        let actual_sha = sha256_hex(&disk_bytes);
        if actual_bytes != expected_entry.bytes || actual_sha != expected_entry.sha256 {
            return Err(TypeScriptEmitError::InvalidProvenance(format!(
                "stale or tampered output `{}`: expected {} bytes (sha256 {}), found {} bytes (sha256 {})",
                expected_entry.path,
                expected_entry.bytes,
                expected_entry.sha256,
                actual_bytes,
                actual_sha
            )));
        }
    }

    Ok(())
}

fn read_expected_file(path: &Path, display_name: &str) -> Result<Vec<u8>, TypeScriptEmitError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(
            TypeScriptEmitError::InvalidProvenance(format!("missing `{display_name}`")),
        ),
        Err(err) => Err(TypeScriptEmitError::InvalidProvenance(format!(
            "failed to read `{display_name}`: {err}"
        ))),
    }
}

fn compare_manifests(
    actual: &ProvenanceManifest,
    expected: &ProvenanceManifest,
) -> Result<(), TypeScriptEmitError> {
    if actual.manifest_version != expected.manifest_version {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "manifestVersion mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.manifest_version, actual.manifest_version
        )));
    }
    if actual.format != expected.format {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "format mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.format, actual.format
        )));
    }
    if actual.profile != expected.profile {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "profile mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.profile, actual.profile
        )));
    }
    if actual.canon_fingerprint != expected.canon_fingerprint {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "canonFingerprint mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.canon_fingerprint, actual.canon_fingerprint
        )));
    }
    if actual.modes != expected.modes {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "modes mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected zod={}, parleyVous={}, found zod={}, parleyVous={}",
            expected.modes.zod,
            expected.modes.parley_vous,
            actual.modes.zod,
            actual.modes.parley_vous
        )));
    }
    if actual.emitter != expected.emitter {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "emitter mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}@{}`, found `{}@{}`",
            expected.emitter.name,
            expected.emitter.version,
            actual.emitter.name,
            actual.emitter.version
        )));
    }
    if actual.source_digest != expected.source_digest {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "sourceDigest mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    if actual.l1_digest != expected.l1_digest {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "l1Digest mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    if actual.corpus_digest != expected.corpus_digest {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "corpusDigest mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    if actual.outputs != expected.outputs {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "outputs mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    Ok(())
}

fn serialize_provenance_manifest(
    manifest: &ProvenanceManifest,
) -> Result<String, TypeScriptEmitError> {
    let mut json = serde_json::to_string_pretty(manifest)?;
    json.push('\n');
    Ok(normalize_lf(&json))
}

fn verify_manifest_against_bundle(
    bundle: &TypeScriptBundle,
    manifest: &ProvenanceManifest,
) -> Result<(), TypeScriptEmitError> {
    if manifest.manifest_version != PROVENANCE_MANIFEST_VERSION {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "unsupported manifestVersion `{}`",
            manifest.manifest_version
        )));
    }
    if manifest.format != FORMAT_V1 {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "unsupported format `{}`",
            manifest.format
        )));
    }
    if manifest.profile != PROFILE_V1 {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "unsupported profile `{}`",
            manifest.profile
        )));
    }
    validate_sha256_hex(&manifest.canon_fingerprint, "canonFingerprint")?;
    if let Some(ref digest) = manifest.source_digest {
        validate_sha256_hex(digest, "sourceDigest")?;
    }
    if let Some(ref digest) = manifest.l1_digest {
        validate_sha256_hex(digest, "l1Digest")?;
    }
    if let Some(ref digest) = manifest.corpus_digest {
        validate_sha256_hex(digest, "corpusDigest")?;
    }

    let entries = bundle_entries(bundle);
    if manifest.outputs.len() != entries.len() {
        return Err(TypeScriptEmitError::InvalidProvenance(
            "manifest outputs count does not match bundle".to_owned(),
        ));
    }

    let mut prev_path: Option<&str> = None;
    for (entry, (expected_path, expected_content)) in manifest.outputs.iter().zip(entries.iter()) {
        validate_relative_output_path(&entry.path)?;
        if let Some(prev) = prev_path
            && entry.path.as_str() <= prev
        {
            return Err(TypeScriptEmitError::InvalidProvenance(
                "manifest outputs must be strictly sorted".to_owned(),
            ));
        }
        prev_path = Some(entry.path.as_str());

        if entry.path != *expected_path {
            return Err(TypeScriptEmitError::InvalidProvenance(format!(
                "manifest output path `{}` does not match `{expected_path}`",
                entry.path
            )));
        }
        let expected_sha = sha256_hex(expected_content.as_bytes());
        let expected_bytes = u64::try_from(expected_content.len()).map_err(|_| {
            TypeScriptEmitError::InvalidProvenance("output length exceeds u64 range".to_owned())
        })?;
        if entry.sha256 != expected_sha || entry.bytes != expected_bytes {
            return Err(TypeScriptEmitError::InvalidProvenance(format!(
                "manifest digest/size mismatch for `{}`",
                entry.path
            )));
        }
    }

    Ok(())
}

fn read_previous_owned_paths(dir: &Path) -> Vec<String> {
    let manifest_path = dir.join(PROVENANCE_MANIFEST_FILENAME);
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return Vec::new();
    };
    let Ok(prev) = serde_json::from_str::<ProvenanceManifest>(&raw) else {
        return Vec::new();
    };
    if prev.manifest_version != PROVENANCE_MANIFEST_VERSION {
        return Vec::new();
    }
    prev.outputs
        .into_iter()
        .filter(|entry| validate_relative_output_path(&entry.path).is_ok())
        .map(|entry| entry.path)
        .collect()
}

fn validate_sha256_hex(value: &str, field: &str) -> Result<(), TypeScriptEmitError> {
    let valid = value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if !valid {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "{field} must be a 64-character lowercase hex SHA-256 digest"
        )));
    }
    Ok(())
}

fn validate_relative_output_path(path: &str) -> Result<(), TypeScriptEmitError> {
    if path.is_empty() || path.contains('\\') || path == PROVENANCE_MANIFEST_FILENAME {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "invalid output path `{path}`"
        )));
    }
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        return Err(TypeScriptEmitError::InvalidProvenance(format!(
            "output path `{path}` must be relative"
        )));
    }
    let mut components = candidate.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(TypeScriptEmitError::InvalidProvenance(format!(
            "output path `{path}` must be a single relative filename"
        ))),
    }
}

fn bundle_entries(bundle: &TypeScriptBundle) -> Vec<(&'static str, String)> {
    let mut entries = vec![
        ("cli.parser.ts", normalize_lf(&bundle.parser_ts)),
        ("cli.schemas.ts", normalize_lf(&bundle.schemas_ts)),
        ("cli.types.ts", normalize_lf(&bundle.types_ts)),
    ];
    if let Some(ref parley_ts) = bundle.parley_ts {
        entries.push(("cli.parley.ts", normalize_lf(parley_ts)));
    }
    if let Some(ref zod_ts) = bundle.zod_ts {
        entries.push(("cli.zod.ts", normalize_lf(zod_ts)));
    }
    entries.sort_by_key(|(a, _)| *a);
    entries
}

fn normalize_lf(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}
