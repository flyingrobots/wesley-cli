//! RED -> GREEN provenance manifest and clean-directory reproducibility tests
//! (`crates/wesley-cli-typescript`, RFC 0001 §8.2, Gate G5).

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use wesley_cli_canon::{CanonV1, decode_strict_json, fingerprint_v1};
use wesley_cli_typescript::{
    PROVENANCE_MANIFEST_FILENAME, PROVENANCE_MANIFEST_VERSION, ProvenanceManifest,
    ProvenanceMetadata, TypeScriptEmitOptions, check_dir, emit_provenance_manifest,
    emit_provenance_manifest_json, emit_to_dir, emit_typescript_with_options,
    write_typescript_bundle_atomic,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "wesley-cli-ts-provenance-{prefix}-{}-{id}",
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

    let options = TypeScriptEmitOptions {
        zod: true,
        parley_vous: false,
    };
    let bundle = emit_typescript_with_options(&canon, options).expect("emit bundle");

    // Optional metadata omitted: optional fields should be None and omitted from JSON.
    let minimal_manifest =
        emit_provenance_manifest(&canon, &bundle, options, &ProvenanceMetadata::default())
            .expect("emit minimal provenance manifest");
    assert_eq!(
        minimal_manifest.manifest_version,
        PROVENANCE_MANIFEST_VERSION
    );
    assert_eq!(minimal_manifest.format, "wesley.cli.canon/v1");
    assert_eq!(minimal_manifest.profile, "cli/v1");
    assert_eq!(minimal_manifest.canon_fingerprint, expected_fingerprint);
    assert_eq!(minimal_manifest.source_digest, None);
    assert_eq!(minimal_manifest.l1_digest, None);
    assert_eq!(minimal_manifest.corpus_digest, None);
    assert_eq!(minimal_manifest.emitter.name, "wesley-cli-typescript");
    assert_eq!(minimal_manifest.emitter.version, env!("CARGO_PKG_VERSION"));
    assert!(minimal_manifest.modes.zod);
    assert!(!minimal_manifest.modes.parley_vous);

    let minimal_json =
        emit_provenance_manifest_json(&canon, &bundle, options, &ProvenanceMetadata::default())
            .expect("serialize minimal manifest");
    let minimal_val: Value = serde_json::from_str(&minimal_json).expect("parse minimal JSON");
    assert!(minimal_val.get("sourceDigest").is_none());
    assert!(minimal_val.get("l1Digest").is_none());
    assert!(minimal_val.get("corpusDigest").is_none());
    assert_eq!(minimal_val["modes"]["zod"], Value::Bool(true));
    assert_eq!(minimal_val["modes"]["parleyVous"], Value::Bool(false));

    // Full metadata provided.
    let metadata = ProvenanceMetadata {
        source_digest: Some(source_digest.clone()),
        l1_digest: Some(l1_digest.clone()),
        corpus_digest: Some(corpus_digest.clone()),
    };
    let manifest = emit_provenance_manifest(&canon, &bundle, options, &metadata)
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
    assert_eq!(
        paths,
        vec![
            "cli.parser.ts",
            "cli.schemas.ts",
            "cli.types.ts",
            "cli.zod.ts",
        ]
    );
    assert!(!paths.contains(&PROVENANCE_MANIFEST_FILENAME));

    let expected_contents: BTreeMap<&str, &str> = BTreeMap::from([
        ("cli.parser.ts", bundle.parser_ts.as_str()),
        ("cli.schemas.ts", bundle.schemas_ts.as_str()),
        ("cli.types.ts", bundle.types_ts.as_str()),
        (
            "cli.zod.ts",
            bundle.zod_ts.as_deref().expect("zod_ts present"),
        ),
    ]);
    for entry in &manifest.outputs {
        let content = expected_contents
            .get(entry.path.as_str())
            .expect("expected output file");
        assert_eq!(entry.sha256, sha256_hex(content.as_bytes()));
        assert_eq!(
            entry.bytes,
            u64::try_from(content.len()).expect("byte length fits u64")
        );
    }
}

#[test]
fn clean_directory_four_mode_replay_is_byte_identical_and_base_invariant() {
    let modes = [
        (
            "default",
            TypeScriptEmitOptions {
                zod: false,
                parley_vous: false,
            },
        ),
        (
            "zod",
            TypeScriptEmitOptions {
                zod: true,
                parley_vous: false,
            },
        ),
        (
            "parley-vous",
            TypeScriptEmitOptions {
                zod: false,
                parley_vous: true,
            },
        ),
        (
            "zod-parley-vous",
            TypeScriptEmitOptions {
                zod: true,
                parley_vous: true,
            },
        ),
    ];

    let corpus_manifest_bytes =
        fs::read(repo_root().join("corpus/cli-v1/manifest.json")).expect("read corpus manifest");
    let metadata = ProvenanceMetadata {
        source_digest: Some(sha256_hex(b"source-fixture")),
        l1_digest: Some(sha256_hex(b"l1-fixture")),
        corpus_digest: Some(sha256_hex(&corpus_manifest_bytes)),
    };

    for fixture in [
        "canon/positive/qw.canon.json",
        "canon/positive/numeric-and-list.canon.json",
    ] {
        let canon = load_canon(fixture);
        let replay_root_a = TempDirGuard::new("replay-a");
        let replay_root_b = TempDirGuard::new("replay-b");

        let mut base_snapshots: Option<(Vec<u8>, Vec<u8>, Vec<u8>)> = None;

        for (label, options) in modes {
            let dir_a = replay_root_a.path().join(label);
            let dir_b = replay_root_b.path().join(label);

            let manifest_a =
                emit_to_dir(&canon, &dir_a, options, &metadata).expect("emit replay A");
            let manifest_b =
                emit_to_dir(&canon, &dir_b, options, &metadata).expect("emit replay B");
            assert_eq!(manifest_a, manifest_b);

            let files_a = collect_dir_bytes(&dir_a);
            let files_b = collect_dir_bytes(&dir_b);
            assert_eq!(
                files_a, files_b,
                "clean-directory replay mismatch for {fixture} mode {label}"
            );

            // Verify no CRLF, no host path leakage, and valid provenance JSON.
            for (name, bytes) in &files_a {
                let text = std::str::from_utf8(bytes).expect("output is utf8");
                assert!(!text.contains("\r\n"), "{name} must use LF line endings");
                assert!(
                    !text.contains("replay-a") && !text.contains("replay-b"),
                    "{name} must not leak directory paths"
                );
            }

            let parsed_manifest: ProvenanceManifest = serde_json::from_slice(
                files_a
                    .get(PROVENANCE_MANIFEST_FILENAME)
                    .expect("cli.provenance.json emitted"),
            )
            .expect("parse emitted cli.provenance.json");
            assert_eq!(parsed_manifest, manifest_a);
            assert_eq!(parsed_manifest.modes.zod, options.zod);
            assert_eq!(parsed_manifest.modes.parley_vous, options.parley_vous);
            assert_eq!(files_a.contains_key("cli.zod.ts"), options.zod);
            assert_eq!(files_a.contains_key("cli.parley.ts"), options.parley_vous);

            // Base files must remain byte-identical across all 4 modes.
            let current_base = (
                files_a.get("cli.types.ts").expect("cli.types.ts").clone(),
                files_a.get("cli.parser.ts").expect("cli.parser.ts").clone(),
                files_a
                    .get("cli.schemas.ts")
                    .expect("cli.schemas.ts")
                    .clone(),
            );
            if let Some(ref expected_base) = base_snapshots {
                assert_eq!(
                    &current_base, expected_base,
                    "base files changed under mode {label} for {fixture}"
                );
            } else {
                base_snapshots = Some(current_base);
            }
        }
    }
}

#[test]
fn invalid_canon_and_invalid_metadata_fail_closed_with_zero_partial_files() {
    let parent = TempDirGuard::new("fail-closed");

    // 1. Invalid Canon into non-existent directory must not create the directory.
    let mut invalid_canon = load_canon("canon/positive/qw.canon.json");
    invalid_canon.format = "wesley.cli.canon/v999".to_owned();
    let non_existent_dir = parent.path().join("never-created");
    let err = emit_to_dir(
        &invalid_canon,
        &non_existent_dir,
        TypeScriptEmitOptions::default(),
        &ProvenanceMetadata::default(),
    )
    .expect_err("invalid canon must fail closed");
    let _ = err;
    assert!(
        !non_existent_dir.exists(),
        "failed emission must not create destination directory"
    );

    // 2. Invalid metadata into existing directory with sentinel must leave it untouched.
    let valid_canon = load_canon("canon/positive/qw.canon.json");
    let existing_dir = parent.path().join("existing");
    fs::create_dir_all(&existing_dir).expect("create existing dir");
    fs::write(existing_dir.join("keep.txt"), b"sentinel\n").expect("write sentinel");

    let bad_metadata = ProvenanceMetadata {
        source_digest: Some("not-a-valid-sha256".to_owned()),
        l1_digest: None,
        corpus_digest: None,
    };
    assert!(
        emit_to_dir(
            &valid_canon,
            &existing_dir,
            TypeScriptEmitOptions::default(),
            &bad_metadata,
        )
        .is_err(),
        "invalid provenance digest must fail closed"
    );
    let remaining = collect_dir_bytes(&existing_dir);
    assert_eq!(remaining.len(), 1);
    assert_eq!(
        remaining.get("keep.txt").map(Vec::as_slice),
        Some(b"sentinel\n".as_slice())
    );

    // 3. Tampered manifest passed to write_typescript_bundle_atomic must fail closed.
    let bundle = emit_typescript_with_options(&valid_canon, TypeScriptEmitOptions::default())
        .expect("emit bundle");
    let mut tampered_manifest = emit_provenance_manifest(
        &valid_canon,
        &bundle,
        TypeScriptEmitOptions::default(),
        &ProvenanceMetadata::default(),
    )
    .expect("emit manifest");
    tampered_manifest.outputs[0].path = "../escape.ts".to_owned();
    assert!(
        write_typescript_bundle_atomic(&existing_dir, &bundle, &tampered_manifest).is_err(),
        "path traversal in manifest must fail closed"
    );
    assert_eq!(collect_dir_bytes(&existing_dir).len(), 1);

    // 4. Stale-file cleanup limited to paths owned by previous verified manifest.
    let both_options = TypeScriptEmitOptions {
        zod: true,
        parley_vous: true,
    };
    emit_to_dir(
        &valid_canon,
        &existing_dir,
        both_options,
        &ProvenanceMetadata::default(),
    )
    .expect("emit all optional files");
    assert!(existing_dir.join("cli.zod.ts").exists());
    assert!(existing_dir.join("cli.parley.ts").exists());
    assert!(existing_dir.join("keep.txt").exists());

    emit_to_dir(
        &valid_canon,
        &existing_dir,
        TypeScriptEmitOptions::default(),
        &ProvenanceMetadata::default(),
    )
    .expect("re-emit default mode");
    assert!(!existing_dir.join("cli.zod.ts").exists());
    assert!(!existing_dir.join("cli.parley.ts").exists());
    assert!(existing_dir.join("cli.types.ts").exists());
    assert!(existing_dir.join("cli.parser.ts").exists());
    assert!(existing_dir.join("cli.schemas.ts").exists());
    assert!(existing_dir.join(PROVENANCE_MANIFEST_FILENAME).exists());
    assert_eq!(
        fs::read(existing_dir.join("keep.txt")).expect("read sentinel"),
        b"sentinel\n"
    );
}

#[test]
fn check_dir_verifies_fresh_outputs_and_detects_drift_without_mutating() {
    let canon = load_canon("canon/positive/qw.canon.json");
    let metadata = ProvenanceMetadata {
        source_digest: Some(sha256_hex(b"qw-sdl-fixture")),
        l1_digest: None,
        corpus_digest: None,
    };

    let modes = [
        TypeScriptEmitOptions {
            zod: false,
            parley_vous: false,
        },
        TypeScriptEmitOptions {
            zod: true,
            parley_vous: false,
        },
        TypeScriptEmitOptions {
            zod: false,
            parley_vous: true,
        },
        TypeScriptEmitOptions {
            zod: true,
            parley_vous: true,
        },
    ];

    for (idx, options) in modes.into_iter().enumerate() {
        let dir = TempDirGuard::new(&format!("check-mode-{idx}"));
        emit_to_dir(&canon, dir.path(), options, &metadata).expect("emit mode");
        fs::write(dir.path().join("keep.txt"), b"user-file\n").expect("write unrelated file");
        check_dir(&canon, dir.path(), options, &metadata)
            .expect("fresh output with unrelated file must pass check_dir");
    }

    let dir = TempDirGuard::new("check-drift");
    let options = TypeScriptEmitOptions {
        zod: false,
        parley_vous: true,
    };
    emit_to_dir(&canon, dir.path(), options, &metadata).expect("emit initial bundle");

    // 1. Mode mismatch fails without mutating.
    let wrong_mode = TypeScriptEmitOptions {
        zod: true,
        parley_vous: true,
    };
    assert!(check_dir(&canon, dir.path(), wrong_mode, &metadata).is_err());

    // 2. Source digest mismatch fails without mutating.
    let wrong_meta = ProvenanceMetadata {
        source_digest: Some(sha256_hex(b"different-sdl")),
        l1_digest: None,
        corpus_digest: None,
    };
    assert!(check_dir(&canon, dir.path(), options, &wrong_meta).is_err());

    // 3. Unexpected stale optional file (cli.zod.ts while zod=false) fails without mutating.
    let extra_zod = dir.path().join("cli.zod.ts");
    fs::write(&extra_zod, b"// stale zod\n").expect("write stale cli.zod.ts");
    assert!(check_dir(&canon, dir.path(), options, &metadata).is_err());
    assert_eq!(
        fs::read(&extra_zod).expect("stale file preserved"),
        b"// stale zod\n"
    );
    fs::remove_file(&extra_zod).expect("remove stale cli.zod.ts");
    check_dir(&canon, dir.path(), options, &metadata).expect("clean again");

    // 4. Tampered generated file fails without mutating bytes or mtime.
    let parser_path = dir.path().join("cli.parser.ts");
    let mut tampered = fs::read(&parser_path).expect("read cli.parser.ts");
    tampered.extend_from_slice(b"\n// tampered\n");
    fs::write(&parser_path, &tampered).expect("write tampered cli.parser.ts");
    let mtime_before = fs::metadata(&parser_path)
        .expect("metadata before")
        .modified()
        .expect("mtime before");
    let err = check_dir(&canon, dir.path(), options, &metadata)
        .expect_err("tampered file must fail check_dir");
    assert!(
        err.to_string().contains("cli.parser.ts"),
        "diagnostic should name tampered file: {err}"
    );
    assert_eq!(
        fs::read(&parser_path).expect("read after check_dir"),
        tampered,
        "check_dir must not mutate tampered file bytes"
    );
    assert_eq!(
        fs::metadata(&parser_path)
            .expect("metadata after")
            .modified()
            .expect("mtime after"),
        mtime_before,
        "check_dir must not mutate tampered file mtime"
    );

    // 5. Missing provenance manifest fails without creating it.
    let manifest_path = dir.path().join(PROVENANCE_MANIFEST_FILENAME);
    fs::remove_file(&manifest_path).expect("remove manifest");
    assert!(check_dir(&canon, dir.path(), options, &metadata).is_err());
    assert!(
        !manifest_path.exists(),
        "check_dir must not recreate missing provenance manifest"
    );

    // 6. Non-directory path fails cleanly.
    let file_path = dir.path().join("not-a-dir");
    fs::write(&file_path, b"file").expect("write regular file");
    assert!(check_dir(&canon, &file_path, options, &metadata).is_err());
}
