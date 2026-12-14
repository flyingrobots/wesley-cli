//! RED -> GREEN provenance manifest and atomic directory staging tests
//! (`crates/wesley-cli-rust`, RFC 0001 §8.2, flyingrobots/wesley-cli#40).

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use wesley_cli_canon::{CanonV1, FORMAT_V1, PROFILE_V1, decode_strict_json, fingerprint_v1};
use wesley_cli_rust::{
    Error, PROVENANCE_MANIFEST_FILENAME, PROVENANCE_MANIFEST_VERSION, RUST_MODULE_FILENAME,
    RustProvenanceEmitter, RustProvenanceManifest, RustProvenanceMetadata, RustProvenanceModes,
    RustProvenanceOutputEntry, Target, emit, emit_provenance_manifest,
    emit_provenance_manifest_json, emit_to_dir, write_rust_outputs_atomic,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "wesley-cli-rust-provenance-{prefix}-{}-{id}",
            std::process::id()
        ));
        if path.exists() {
            fs::remove_dir_all(&path).expect("clean stale temp dir");
        }
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn load_canon(rel_path: &str) -> CanonV1 {
    let path = repo_root().join("corpus/cli-v1").join(rel_path);
    let raw = fs::read_to_string(&path).expect("read canon fixture");
    decode_strict_json(&raw).expect("decode canon fixture")
}

fn load_parley_vous_canon() -> CanonV1 {
    let ir = wesley_core::lower_schema_sdl(include_str!("tool.graphql"))
        .expect("lower tool.graphql to L1 IR");
    wesley_cli_lowering::lower_ir(&ir).expect("lower L1 IR to CanonV1")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn collect_dir_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(dir).expect("read output dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        assert!(
            path.is_file(),
            "unexpected non-file entry in output dir: {}",
            path.display()
        );
        let name = entry
            .file_name()
            .into_string()
            .expect("utf8 output filename");
        let bytes = fs::read(&path).expect("read output file");
        files.insert(name, bytes);
    }
    files
}

#[test]
fn provenance_manifest_records_canon_fingerprint_metadata_modes_and_sorted_outputs() {
    let canon = load_canon("canon/positive/qw.canon.json");
    let expected_fingerprint = fingerprint_v1(&canon).expect("canon fingerprint");

    let corpus_manifest_bytes =
        fs::read(repo_root().join("corpus/cli-v1/manifest.json")).expect("read corpus manifest");
    let corpus_digest = sha256_hex(&corpus_manifest_bytes);
    let l1_ir_bytes =
        fs::read(repo_root().join("crates/wesley-cli-lowering/tests/fixtures/qw.ir.json"))
            .expect("read l1 ir fixture");
    let l1_digest = sha256_hex(&l1_ir_bytes);
    let source_digest = sha256_hex(b"type Query { ok: Boolean! }");

    let module_source = emit(&canon, Target::Standalone).expect("emit standalone rust module");

    // Optional metadata omitted: optional fields should be None and omitted from JSON.
    let minimal_manifest = emit_provenance_manifest(
        &canon,
        Target::Standalone,
        &module_source,
        &RustProvenanceMetadata::default(),
    )
    .expect("emit minimal provenance manifest");
    assert_eq!(
        minimal_manifest.manifest_version,
        PROVENANCE_MANIFEST_VERSION
    );
    assert_eq!(minimal_manifest.format, FORMAT_V1);
    assert_eq!(minimal_manifest.profile, PROFILE_V1);
    assert_eq!(minimal_manifest.canon_fingerprint, expected_fingerprint);
    assert_eq!(minimal_manifest.source_digest, None);
    assert_eq!(minimal_manifest.l1_digest, None);
    assert_eq!(minimal_manifest.corpus_digest, None);
    assert_eq!(minimal_manifest.emitter.name, "wesley-cli-rust");
    assert_eq!(minimal_manifest.emitter.version, env!("CARGO_PKG_VERSION"));
    assert!(!minimal_manifest.modes.parley_vous);

    let minimal_json = emit_provenance_manifest_json(
        &canon,
        Target::Standalone,
        &module_source,
        &RustProvenanceMetadata::default(),
    )
    .expect("serialize minimal manifest");
    assert!(!minimal_json.contains("\r\n"));
    let minimal_val: Value = serde_json::from_str(&minimal_json).expect("parse minimal JSON");
    assert!(minimal_val.get("sourceDigest").is_none());
    assert!(minimal_val.get("l1Digest").is_none());
    assert!(minimal_val.get("corpusDigest").is_none());
    assert_eq!(minimal_val["modes"]["parleyVous"], Value::Bool(false));

    // Full metadata provided.
    let metadata = RustProvenanceMetadata {
        source_digest: Some(source_digest.clone()),
        l1_digest: Some(l1_digest.clone()),
        corpus_digest: Some(corpus_digest.clone()),
    };
    let manifest = emit_provenance_manifest(&canon, Target::Standalone, &module_source, &metadata)
        .expect("emit full provenance manifest");
    assert_eq!(
        manifest.source_digest.as_deref(),
        Some(source_digest.as_str())
    );
    assert_eq!(manifest.l1_digest.as_deref(), Some(l1_digest.as_str()));
    assert_eq!(
        manifest.corpus_digest.as_deref(),
        Some(corpus_digest.as_str())
    );

    let paths: Vec<&str> = manifest
        .outputs
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(paths, vec![RUST_MODULE_FILENAME]);
    assert!(!paths.contains(&PROVENANCE_MANIFEST_FILENAME));

    let entry = &manifest.outputs[0];
    assert_eq!(entry.sha256, sha256_hex(module_source.as_bytes()));
    assert_eq!(
        entry.bytes,
        u64::try_from(module_source.len()).expect("byte length fits u64")
    );

    // ParleyVous target mode records parleyVous = true.
    let pv_canon = load_parley_vous_canon();
    let pv_source = emit(&pv_canon, Target::ParleyVous).expect("emit parley-vous rust module");
    let pv_manifest = emit_provenance_manifest(
        &pv_canon,
        Target::ParleyVous,
        &pv_source,
        &RustProvenanceMetadata::default(),
    )
    .expect("emit parley-vous manifest");
    assert!(pv_manifest.modes.parley_vous);
    assert_eq!(pv_manifest.outputs.len(), 1);
    assert_eq!(pv_manifest.outputs[0].path, RUST_MODULE_FILENAME);
    assert_eq!(
        pv_manifest.outputs[0].sha256,
        sha256_hex(pv_source.as_bytes())
    );
}

#[test]
fn emit_to_dir_writes_verified_files_without_timestamps_or_absolute_paths() {
    let root = TempDirGuard::new("clean-emit");
    let out_dir = root.path().join("nested-out-unique-marker");

    let canon = load_canon("canon/positive/qw.canon.json");
    let metadata = RustProvenanceMetadata {
        source_digest: Some(sha256_hex(b"source-fixture")),
        l1_digest: Some(sha256_hex(b"l1-fixture")),
        corpus_digest: Some(sha256_hex(b"corpus-fixture")),
    };

    let manifest = emit_to_dir(&canon, Target::Standalone, &out_dir, &metadata)
        .expect("emit standalone to dir");
    let files = collect_dir_bytes(&out_dir);
    assert_eq!(files.len(), 2);
    assert!(files.contains_key(RUST_MODULE_FILENAME));
    assert!(files.contains_key(PROVENANCE_MANIFEST_FILENAME));

    let manifest_bytes = files
        .get(PROVENANCE_MANIFEST_FILENAME)
        .expect("manifest bytes");
    let manifest_text = std::str::from_utf8(manifest_bytes).expect("manifest is utf8");
    assert!(!manifest_text.contains("\r\n"), "manifest must use LF");
    assert!(
        !manifest_text.contains("nested-out-unique-marker"),
        "manifest must not leak output directory name"
    );
    let out_dir_str = out_dir.to_string_lossy();
    assert!(
        !manifest_text.contains(out_dir_str.as_ref()),
        "manifest must not leak absolute directory path"
    );

    // Harvest top-level keys: only the documented deterministic schema fields may appear
    // (no timestamp fields like generatedAt/createdAt/timestamp).
    let parsed_val: Value = serde_json::from_str(manifest_text).expect("parse manifest JSON");
    let obj = parsed_val.as_object().expect("manifest is JSON object");
    let keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    for key in &keys {
        let lower = key.to_ascii_lowercase();
        assert!(
            !lower.contains("time") && !lower.contains("date") && !lower.contains("created"),
            "unexpected timestamp-like field in manifest: {key}"
        );
    }

    let parsed_manifest: RustProvenanceManifest =
        serde_json::from_str(manifest_text).expect("deserialize manifest");
    assert_eq!(parsed_manifest, manifest);

    let module_bytes = files.get(RUST_MODULE_FILENAME).expect("cli.rs bytes");
    let module_text = std::str::from_utf8(module_bytes).expect("cli.rs is utf8");
    assert!(!module_text.contains("\r\n"), "cli.rs must use LF");
    assert_eq!(manifest.outputs[0].sha256, sha256_hex(module_bytes));
    assert_eq!(
        manifest.outputs[0].bytes,
        u64::try_from(module_bytes.len()).expect("len fits u64")
    );
}

#[test]
fn invalid_canon_and_invalid_hex_digests_fail_closed_with_zero_partial_files() {
    let parent = TempDirGuard::new("fail-closed");

    // 1. Invalid Canon into non-existent directory must not create the directory.
    let mut invalid_canon = load_canon("canon/positive/qw.canon.json");
    invalid_canon.format = "wesley.cli.canon/v999".to_owned();
    let non_existent_dir = parent.path().join("never-created");
    let err = emit_to_dir(
        &invalid_canon,
        Target::Standalone,
        &non_existent_dir,
        &RustProvenanceMetadata::default(),
    )
    .expect_err("invalid canon must fail closed");
    assert!(
        matches!(err, Error::Canon(_)),
        "expected Error::Canon for invalid canon, got {err:?}"
    );
    assert!(
        !non_existent_dir.exists(),
        "failed emission must not create destination directory"
    );

    // 2. Invalid metadata digests (non-hex, short, uppercase) must fail closed without touching dir.
    let valid_canon = load_canon("canon/positive/qw.canon.json");
    let existing_dir = parent.path().join("existing");
    fs::create_dir_all(&existing_dir).expect("create existing dir");
    fs::write(existing_dir.join("keep.txt"), b"sentinel\n").expect("write sentinel");

    let bad_cases = [
        (
            "sourceDigest",
            RustProvenanceMetadata {
                source_digest: Some("not-a-valid-sha256".to_owned()),
                l1_digest: None,
                corpus_digest: None,
            },
        ),
        (
            "l1Digest",
            RustProvenanceMetadata {
                source_digest: None,
                l1_digest: Some("A".repeat(64)),
                corpus_digest: None,
            },
        ),
        (
            "corpusDigest",
            RustProvenanceMetadata {
                source_digest: None,
                l1_digest: None,
                corpus_digest: Some("a".repeat(63)),
            },
        ),
    ];
    for (field, bad_metadata) in &bad_cases {
        let err = emit_to_dir(
            &valid_canon,
            Target::Standalone,
            &existing_dir,
            bad_metadata,
        )
        .expect_err("invalid provenance digest must fail closed");
        assert!(
            matches!(&err, Error::InvalidProvenance(msg) if msg.contains(field)),
            "expected Error::InvalidProvenance naming {field}, got {err:?}"
        );
        let remaining = collect_dir_bytes(&existing_dir);
        assert_eq!(remaining.len(), 1);
        assert_eq!(
            remaining.get("keep.txt").map(Vec::as_slice),
            Some(b"sentinel\n".as_slice())
        );
    }
}

#[test]
fn path_traversal_and_tampered_manifest_fail_closed() {
    let parent = TempDirGuard::new("tampered");
    let existing_dir = parent.path().join("existing");
    fs::create_dir_all(&existing_dir).expect("create existing dir");
    fs::write(existing_dir.join("keep.txt"), b"sentinel\n").expect("write sentinel");

    let valid_canon = load_canon("canon/positive/qw.canon.json");
    let module_source = emit(&valid_canon, Target::Standalone).expect("emit rust module");
    let base_manifest = emit_provenance_manifest(
        &valid_canon,
        Target::Standalone,
        &module_source,
        &RustProvenanceMetadata::default(),
    )
    .expect("emit manifest");

    // Path traversal rejected.
    let mut traversal = base_manifest.clone();
    traversal.outputs[0].path = "../escape.rs".to_owned();
    assert!(
        write_rust_outputs_atomic(&existing_dir, &module_source, &traversal).is_err(),
        "path traversal in manifest must fail closed"
    );
    assert_eq!(collect_dir_bytes(&existing_dir).len(), 1);

    // Absolute path rejected.
    let mut absolute = base_manifest.clone();
    absolute.outputs[0].path = "/tmp/escape.rs".to_owned();
    assert!(
        write_rust_outputs_atomic(&existing_dir, &module_source, &absolute).is_err(),
        "absolute path in manifest must fail closed"
    );
    assert_eq!(collect_dir_bytes(&existing_dir).len(), 1);

    // Digest mismatch rejected.
    let mut bad_digest = base_manifest;
    bad_digest.outputs[0].sha256 = "0".repeat(64);
    assert!(
        write_rust_outputs_atomic(&existing_dir, &module_source, &bad_digest).is_err(),
        "digest mismatch in manifest must fail closed"
    );
    assert_eq!(collect_dir_bytes(&existing_dir).len(), 1);
}

#[test]
fn emit_to_dir_preserves_unrelated_files_and_cleans_stale_owned_files() {
    let parent = TempDirGuard::new("stale-cleanup");
    let out_dir = parent.path().join("out");
    fs::create_dir_all(&out_dir).expect("create out dir");

    // Unrelated user file must be preserved.
    fs::write(out_dir.join("keep.txt"), b"user-owned\n").expect("write unrelated file");

    // Stale file owned by a prior verified manifest must be cleaned up.
    let stale_bytes = b"// stale generated file\n";
    fs::write(out_dir.join("stale_old.rs"), stale_bytes).expect("write stale file");
    let prior_manifest = RustProvenanceManifest {
        manifest_version: PROVENANCE_MANIFEST_VERSION.to_owned(),
        format: FORMAT_V1.to_owned(),
        profile: PROFILE_V1.to_owned(),
        canon_fingerprint: "a".repeat(64),
        source_digest: None,
        l1_digest: None,
        corpus_digest: None,
        emitter: RustProvenanceEmitter {
            name: "wesley-cli-rust".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        modes: RustProvenanceModes { parley_vous: false },
        outputs: vec![RustProvenanceOutputEntry {
            path: "stale_old.rs".to_owned(),
            sha256: sha256_hex(stale_bytes),
            bytes: u64::try_from(stale_bytes.len()).expect("len fits u64"),
        }],
    };
    let prior_json =
        serde_json::to_string_pretty(&prior_manifest).expect("serialize prior manifest");
    fs::write(out_dir.join(PROVENANCE_MANIFEST_FILENAME), prior_json)
        .expect("write prior manifest");

    let canon = load_canon("canon/positive/qw.canon.json");
    emit_to_dir(
        &canon,
        Target::Standalone,
        &out_dir,
        &RustProvenanceMetadata::default(),
    )
    .expect("re-emit into existing directory");

    assert!(
        !out_dir.join("stale_old.rs").exists(),
        "stale file owned by prior verified manifest must be removed"
    );
    assert!(out_dir.join(RUST_MODULE_FILENAME).exists());
    assert!(out_dir.join(PROVENANCE_MANIFEST_FILENAME).exists());
    assert_eq!(
        fs::read(out_dir.join("keep.txt")).expect("read unrelated file"),
        b"user-owned\n"
    );
}

#[test]
fn emit_to_dir_does_not_delete_files_listed_in_unverified_prior_manifest() {
    let parent = TempDirGuard::new("unverified-prior");
    let out_dir = parent.path().join("out");
    fs::create_dir_all(&out_dir).expect("create out dir");

    fs::write(out_dir.join("precious.rs"), b"// not owned\n").expect("write precious file");
    // Prior manifest with wrong version must not be trusted for deletion.
    let bogus_manifest = r#"{
  "manifestVersion": "wesley.cli.rust.provenance/v999",
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "canonFingerprint": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "emitter": { "name": "wesley-cli-rust", "version": "0.0.0" },
  "modes": { "parleyVous": false },
  "outputs": [
    {
      "path": "precious.rs",
      "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      "bytes": 13
    }
  ]
}
"#;
    fs::write(out_dir.join(PROVENANCE_MANIFEST_FILENAME), bogus_manifest)
        .expect("write bogus manifest");

    let canon = load_canon("canon/positive/qw.canon.json");
    emit_to_dir(
        &canon,
        Target::Standalone,
        &out_dir,
        &RustProvenanceMetadata::default(),
    )
    .expect("emit over unverified prior manifest");

    assert!(
        out_dir.join("precious.rs").exists(),
        "files listed only in an unverified prior manifest must not be deleted"
    );
    assert_eq!(
        fs::read(out_dir.join("precious.rs")).expect("read precious file"),
        b"// not owned\n"
    );
}

#[test]
fn emit_to_dir_preserves_modified_stale_file_and_rolls_back_on_manifest_failure() {
    // 1. Modified stale file listed in a verified prior manifest must NOT be deleted.
    let parent = TempDirGuard::new("modified-stale-and-rollback");
    let out_dir = parent.path().join("out");
    fs::create_dir_all(&out_dir).expect("create out dir");

    let stale_path = out_dir.join("legacy.rs");
    fs::write(&stale_path, b"// user edited content\n").expect("write edited stale file");
    let prior_manifest = format!(
        r#"{{
  "manifestVersion": "{PROVENANCE_MANIFEST_VERSION}",
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "canonFingerprint": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "emitter": {{ "name": "wesley-cli-rust", "version": "0.1.0-alpha.1" }},
  "modes": {{ "parleyVous": false }},
  "outputs": [
    {{
      "path": "legacy.rs",
      "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      "bytes": 23
    }}
  ]
}}
"#
    );
    fs::write(out_dir.join(PROVENANCE_MANIFEST_FILENAME), prior_manifest)
        .expect("write prior manifest");

    let canon = load_canon("canon/positive/qw.canon.json");
    emit_to_dir(
        &canon,
        Target::Standalone,
        &out_dir,
        &RustProvenanceMetadata::default(),
    )
    .expect("emit over modified stale file");
    assert_eq!(
        fs::read(&stale_path).expect("modified stale file must survive"),
        b"// user edited content\n"
    );

    // 2. If manifest publication fails (e.g., cli.provenance.json is a directory), prior cli.rs is restored.
    let rollback_dir = parent.path().join("rollback");
    fs::create_dir_all(rollback_dir.join(PROVENANCE_MANIFEST_FILENAME))
        .expect("create blocking manifest dir");
    fs::write(rollback_dir.join("cli.rs"), b"// previous module\n").expect("write prior cli.rs");

    let err = emit_to_dir(
        &canon,
        Target::Standalone,
        &rollback_dir,
        &RustProvenanceMetadata::default(),
    )
    .expect_err("manifest directory obstacle must fail");
    assert!(matches!(err, wesley_cli_rust::Error::Io(_)));
    assert_eq!(
        fs::read(rollback_dir.join("cli.rs")).expect("prior cli.rs must be restored"),
        b"// previous module\n"
    );
}
