//! Deterministic provenance manifest emission and fail-closed atomic directory staging
//! (`wesley-cli-rust`, RFC 0001 §8.2).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use wesley_cli_canon::{CanonV1, FORMAT_V1, PROFILE_V1, fingerprint_v1, validate_canon};

use crate::{Error, Target, emit};

/// Output filename for the Rust provenance manifest.
pub const PROVENANCE_MANIFEST_FILENAME: &str = "cli.provenance.json";

/// Schema version identifier for [`RustProvenanceManifest`].
pub const PROVENANCE_MANIFEST_VERSION: &str = "wesley.cli.rust.provenance/v1";

/// Output filename for the emitted Rust CLI module.
pub const RUST_MODULE_FILENAME: &str = "cli.rs";

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    canon: &CanonV1,
    target: Target,
    module_source: &str,
    metadata: &RustProvenanceMetadata,
) -> Result<RustProvenanceManifest, Error> {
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

    let entries = module_entries(module_source);
    let mut outputs = Vec::with_capacity(entries.len());
    for (path, content) in entries {
        let bytes = u64::try_from(content.len()).map_err(|_| {
            Error::InvalidProvenance(format!("output `{path}` length exceeds u64 range"))
        })?;
        outputs.push(RustProvenanceOutputEntry {
            path: path.to_owned(),
            sha256: sha256_hex(content.as_bytes()),
            bytes,
        });
    }

    Ok(RustProvenanceManifest {
        manifest_version: PROVENANCE_MANIFEST_VERSION.to_owned(),
        format: FORMAT_V1.to_owned(),
        profile: PROFILE_V1.to_owned(),
        canon_fingerprint,
        source_digest: metadata.source_digest.clone(),
        l1_digest: metadata.l1_digest.clone(),
        corpus_digest: metadata.corpus_digest.clone(),
        emitter: RustProvenanceEmitter {
            name: env!("CARGO_PKG_NAME").to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        modes: RustProvenanceModes {
            parley_vous: matches!(target, Target::ParleyVous),
        },
        outputs,
    })
}

/// Builds and serializes a deterministic [`RustProvenanceManifest`] as pretty UTF-8 LF JSON.
///
/// # Errors
///
/// Returns [`Error`] if [`emit_provenance_manifest`] or JSON serialization fails.
pub fn emit_provenance_manifest_json(
    canon: &CanonV1,
    target: Target,
    module_source: &str,
    metadata: &RustProvenanceMetadata,
) -> Result<String, Error> {
    let manifest = emit_provenance_manifest(canon, target, module_source, metadata)?;
    serialize_provenance_manifest(&manifest)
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
    out_dir: &Path,
    module_source: &str,
    manifest: &RustProvenanceManifest,
) -> Result<(), Error> {
    let entries = module_entries(module_source);
    verify_manifest_against_entries(&entries, manifest)?;
    if out_dir.exists() && !out_dir.is_dir() {
        return Err(Error::InvalidProvenance(
            "output destination exists and is not a directory".to_owned(),
        ));
    }
    let manifest_json = serialize_provenance_manifest(manifest)?;

    let parent = match out_dir.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;

    let stage_id = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stage_dir = parent.join(format!(
        ".wesley-cli-rust-stage-{}-{stage_id}",
        std::process::id()
    ));
    if stage_dir.exists() {
        fs::remove_dir_all(&stage_dir)?;
    }

    let stage_result = (|| -> Result<(), Error> {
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

    if !out_dir.exists() {
        if let Err(err) = fs::rename(&stage_dir, out_dir) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(Error::Io(err));
        }
        return Ok(());
    }

    // Existing directory: preserve unrelated user files, clean only stale files owned by a
    // previous verified manifest whose on-disk contents still match, and roll back any moved
    // files if publication fails partway through.
    let previous_owned = read_previous_owned_entries(out_dir);
    let new_owned: BTreeSet<&str> = entries.iter().map(|(path, _)| *path).collect();

    let backup_dir = stage_dir.join(".backup");
    let mut installed: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();

    let publish_result = (|| -> Result<(), Error> {
        fs::create_dir(&backup_dir)?;
        let mut publish_paths: Vec<&str> = entries.iter().map(|(path, _)| *path).collect();
        publish_paths.push(PROVENANCE_MANIFEST_FILENAME);

        for (idx, rel_path) in publish_paths.iter().enumerate() {
            let dest = out_dir.join(rel_path);
            let backup = if dest.is_file() {
                let backup_path = backup_dir.join(format!("{idx}.bak"));
                fs::rename(&dest, &backup_path)?;
                Some(backup_path)
            } else {
                None
            };
            if let Err(err) = fs::rename(stage_dir.join(rel_path), &dest) {
                if let Some(backup_path) = backup {
                    let _ = fs::rename(backup_path, &dest);
                }
                return Err(Error::Io(err));
            }
            installed.push((dest, backup));
        }

        for old_entry in previous_owned {
            if !new_owned.contains(old_entry.path.as_str()) {
                let candidate = out_dir.join(&old_entry.path);
                if candidate.is_file()
                    && let Ok(disk_bytes) = fs::read(&candidate)
                    && u64::try_from(disk_bytes.len()).ok() == Some(old_entry.bytes)
                    && sha256_hex(&disk_bytes) == old_entry.sha256
                {
                    fs::remove_file(candidate)?;
                }
            }
        }
        Ok(())
    })();

    if publish_result.is_err() {
        for (dest, backup) in installed.into_iter().rev() {
            let _ = fs::remove_file(&dest);
            if let Some(backup_path) = backup {
                let _ = fs::rename(backup_path, &dest);
            }
        }
    }

    let _ = fs::remove_dir_all(&stage_dir);
    publish_result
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
    canon: &CanonV1,
    target: Target,
    out_dir: &Path,
    metadata: &RustProvenanceMetadata,
) -> Result<RustProvenanceManifest, Error> {
    let module_source = emit(canon, target)?;
    let manifest = emit_provenance_manifest(canon, target, &module_source, metadata)?;
    write_rust_outputs_atomic(out_dir, &module_source, &manifest)?;
    Ok(manifest)
}

/// Verifies offline that `out_dir` contains up-to-date, untampered Rust outputs and a matching
/// [`RustProvenanceManifest`] for `(canon, target, metadata)` without mutating any file on disk.
///
/// Fails closed with [`Error::InvalidProvenance`] if `cli.provenance.json` or any listed output
/// file is missing, malformed, stale, or tampered. Unrelated files in `out_dir` are ignored.
///
/// # Errors
///
/// Returns [`Error`] if `canon` fails validation, `metadata` contains an invalid digest, or
/// on-disk artifacts drift from the expected deterministic output.
pub fn check_dir(
    canon: &CanonV1,
    target: Target,
    out_dir: &Path,
    metadata: &RustProvenanceMetadata,
) -> Result<(), Error> {
    let module_source = emit(canon, target)?;
    let expected_manifest = emit_provenance_manifest(canon, target, &module_source, metadata)?;
    let expected_manifest_json = serialize_provenance_manifest(&expected_manifest)?;

    if out_dir.exists() && !out_dir.is_dir() {
        return Err(Error::InvalidProvenance(
            "output destination exists and is not a directory".to_owned(),
        ));
    }

    let manifest_path = out_dir.join(PROVENANCE_MANIFEST_FILENAME);
    let raw_manifest = read_expected_file(&manifest_path, PROVENANCE_MANIFEST_FILENAME)?;
    if raw_manifest.contains(&b'\r') {
        return Err(Error::InvalidProvenance(format!(
            "stale `{PROVENANCE_MANIFEST_FILENAME}`: contains non-LF line endings"
        )));
    }
    let actual_manifest: RustProvenanceManifest =
        serde_json::from_slice(&raw_manifest).map_err(|err| {
            Error::InvalidProvenance(format!("invalid `{PROVENANCE_MANIFEST_FILENAME}`: {err}"))
        })?;

    compare_manifests(&actual_manifest, &expected_manifest)?;

    if raw_manifest.as_slice() != expected_manifest_json.as_bytes() {
        return Err(Error::InvalidProvenance(format!(
            "stale `{PROVENANCE_MANIFEST_FILENAME}`: serialized manifest bytes differ from canonical output"
        )));
    }

    for expected_entry in &expected_manifest.outputs {
        let file_path = out_dir.join(&expected_entry.path);
        let disk_bytes = read_expected_file(&file_path, &expected_entry.path)?;
        let actual_bytes = u64::try_from(disk_bytes.len()).map_err(|_| {
            Error::InvalidProvenance(format!(
                "output `{}` length exceeds u64 range",
                expected_entry.path
            ))
        })?;
        let actual_sha = sha256_hex(&disk_bytes);
        if actual_bytes != expected_entry.bytes || actual_sha != expected_entry.sha256 {
            return Err(Error::InvalidProvenance(format!(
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

fn read_expected_file(path: &Path, display_name: &str) -> Result<Vec<u8>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(Error::InvalidProvenance(
            format!("missing `{display_name}`"),
        )),
        Err(err) => Err(Error::InvalidProvenance(format!(
            "failed to read `{display_name}`: {err}"
        ))),
    }
}

fn compare_manifests(
    actual: &RustProvenanceManifest,
    expected: &RustProvenanceManifest,
) -> Result<(), Error> {
    if actual.manifest_version != expected.manifest_version {
        return Err(Error::InvalidProvenance(format!(
            "manifestVersion mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.manifest_version, actual.manifest_version
        )));
    }
    if actual.format != expected.format {
        return Err(Error::InvalidProvenance(format!(
            "format mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.format, actual.format
        )));
    }
    if actual.profile != expected.profile {
        return Err(Error::InvalidProvenance(format!(
            "profile mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.profile, actual.profile
        )));
    }
    if actual.canon_fingerprint != expected.canon_fingerprint {
        return Err(Error::InvalidProvenance(format!(
            "canonFingerprint mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}`, found `{}`",
            expected.canon_fingerprint, actual.canon_fingerprint
        )));
    }
    if actual.modes != expected.modes {
        return Err(Error::InvalidProvenance(format!(
            "modes mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected parleyVous={}, found parleyVous={}",
            expected.modes.parley_vous, actual.modes.parley_vous
        )));
    }
    if actual.emitter != expected.emitter {
        return Err(Error::InvalidProvenance(format!(
            "emitter mismatch in `{PROVENANCE_MANIFEST_FILENAME}`: expected `{}@{}`, found `{}@{}`",
            expected.emitter.name,
            expected.emitter.version,
            actual.emitter.name,
            actual.emitter.version
        )));
    }
    if actual.source_digest != expected.source_digest {
        return Err(Error::InvalidProvenance(format!(
            "sourceDigest mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    if actual.l1_digest != expected.l1_digest {
        return Err(Error::InvalidProvenance(format!(
            "l1Digest mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    if actual.corpus_digest != expected.corpus_digest {
        return Err(Error::InvalidProvenance(format!(
            "corpusDigest mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    if actual.outputs != expected.outputs {
        return Err(Error::InvalidProvenance(format!(
            "outputs mismatch in `{PROVENANCE_MANIFEST_FILENAME}`"
        )));
    }
    Ok(())
}

fn serialize_provenance_manifest(manifest: &RustProvenanceManifest) -> Result<String, Error> {
    let mut json = serde_json::to_string_pretty(manifest)?;
    json.push('\n');
    Ok(normalize_lf(&json))
}

fn verify_manifest_header(manifest: &RustProvenanceManifest) -> Result<(), Error> {
    if manifest.manifest_version != PROVENANCE_MANIFEST_VERSION {
        return Err(Error::InvalidProvenance(format!(
            "unsupported manifestVersion `{}`",
            manifest.manifest_version
        )));
    }
    if manifest.format != FORMAT_V1 {
        return Err(Error::InvalidProvenance(format!(
            "unsupported format `{}`",
            manifest.format
        )));
    }
    if manifest.profile != PROFILE_V1 {
        return Err(Error::InvalidProvenance(format!(
            "unsupported profile `{}`",
            manifest.profile
        )));
    }
    if manifest.emitter.name != env!("CARGO_PKG_NAME") {
        return Err(Error::InvalidProvenance(format!(
            "unsupported emitter name `{}`",
            manifest.emitter.name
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
    Ok(())
}

fn verify_manifest_against_entries(
    entries: &[(&'static str, String)],
    manifest: &RustProvenanceManifest,
) -> Result<(), Error> {
    verify_manifest_header(manifest)?;

    if manifest.outputs.len() != entries.len() {
        return Err(Error::InvalidProvenance(
            "manifest outputs count does not match emitted outputs".to_owned(),
        ));
    }

    let mut prev_path: Option<&str> = None;
    for (entry, (expected_path, expected_content)) in manifest.outputs.iter().zip(entries.iter()) {
        validate_relative_output_path(&entry.path)?;
        if let Some(prev) = prev_path
            && entry.path.as_str() <= prev
        {
            return Err(Error::InvalidProvenance(
                "manifest outputs must be strictly sorted".to_owned(),
            ));
        }
        prev_path = Some(entry.path.as_str());

        if entry.path != *expected_path {
            return Err(Error::InvalidProvenance(format!(
                "manifest output path `{}` does not match `{expected_path}`",
                entry.path
            )));
        }
        let expected_sha = sha256_hex(expected_content.as_bytes());
        let expected_bytes = u64::try_from(expected_content.len())
            .map_err(|_| Error::InvalidProvenance("output length exceeds u64 range".to_owned()))?;
        if entry.sha256 != expected_sha || entry.bytes != expected_bytes {
            return Err(Error::InvalidProvenance(format!(
                "manifest digest/size mismatch for `{}`",
                entry.path
            )));
        }
    }

    Ok(())
}

fn read_previous_owned_entries(dir: &Path) -> Vec<RustProvenanceOutputEntry> {
    let manifest_path = dir.join(PROVENANCE_MANIFEST_FILENAME);
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return Vec::new();
    };
    let Ok(prev) = serde_json::from_str::<RustProvenanceManifest>(&raw) else {
        return Vec::new();
    };
    if verify_manifest_header(&prev).is_err() {
        return Vec::new();
    }

    let mut owned = Vec::with_capacity(prev.outputs.len());
    let mut prev_path: Option<String> = None;
    for entry in prev.outputs {
        if validate_relative_output_path(&entry.path).is_err()
            || validate_sha256_hex(&entry.sha256, "sha256").is_err()
        {
            return Vec::new();
        }
        if let Some(ref previous) = prev_path
            && entry.path.as_str() <= previous.as_str()
        {
            return Vec::new();
        }
        prev_path = Some(entry.path.clone());
        owned.push(entry);
    }
    owned
}

fn validate_sha256_hex(value: &str, field: &str) -> Result<(), Error> {
    let valid = value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if !valid {
        return Err(Error::InvalidProvenance(format!(
            "{field} must be a 64-character lowercase hex SHA-256 digest"
        )));
    }
    Ok(())
}

fn validate_relative_output_path(path: &str) -> Result<(), Error> {
    if path.is_empty() || path.contains('\\') || path == PROVENANCE_MANIFEST_FILENAME {
        return Err(Error::InvalidProvenance(format!(
            "invalid output path `{path}`"
        )));
    }
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        return Err(Error::InvalidProvenance(format!(
            "output path `{path}` must be relative"
        )));
    }
    let mut components = candidate.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(Error::InvalidProvenance(format!(
            "output path `{path}` must be a single relative filename"
        ))),
    }
}

fn module_entries(module_source: &str) -> Vec<(&'static str, String)> {
    let mut entries = vec![(RUST_MODULE_FILENAME, normalize_lf(module_source))];
    entries.sort_by_key(|(path, _)| *path);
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
