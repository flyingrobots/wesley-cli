//! Drift and cross-language parity checks for `examples/gh-wait/`.
//!
//! Lowers `examples/gh-wait/gh-wait.graphql` once through `wesley-core` +
//! `wesley-cli-lowering`, verifies semantic alignment with the `gh-wait`
//! conformance corpus canon, and asserts that committed Rust (`--parley-vous`)
//! and TypeScript (`--parley-vous`) outputs match fresh generation byte-for-byte
//! and share the exact same `CanonV1` fingerprint and source digest.
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tempfile::TempDir;
use wesley_cli_canon::{CanonV1, fingerprint_v1, validate_canon};
use wesley_cli_lowering::lower_ir;
use wesley_cli_rust::{
    PROVENANCE_MANIFEST_FILENAME as RUST_MANIFEST_FILENAME, RUST_MODULE_FILENAME,
    RustProvenanceManifest, RustProvenanceMetadata, Target, check_dir as check_rust_dir,
    emit_to_dir as emit_rust_to_dir,
};
use wesley_cli_typescript::{
    PROVENANCE_MANIFEST_FILENAME as TS_MANIFEST_FILENAME,
    ProvenanceManifest as TsProvenanceManifest, ProvenanceMetadata as TsProvenanceMetadata,
    TypeScriptEmitOptions, emit_to_dir as emit_ts_to_dir,
};
use wesley_core::lower_schema_sdl;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/wesley-cli sits two levels below repo root")
        .to_path_buf()
}

fn examples_dir() -> PathBuf {
    repo_root().join("examples").join("gh-wait")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn lower_gh_wait_sdl() -> (CanonV1, String) {
    let sdl_path = examples_dir().join("gh-wait.graphql");
    let sdl = fs::read_to_string(&sdl_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", sdl_path.display()));
    let source_digest = sha256_hex(sdl.as_bytes());
    let ir =
        lower_schema_sdl(&sdl).expect("examples/gh-wait/gh-wait.graphql must parse as Wesley SDL");
    let canon = lower_ir(&ir).expect("examples/gh-wait/gh-wait.graphql must lower to CanonV1");
    (canon, source_digest)
}

const TS_OUTPUT_FILES: [&str; 5] = [
    "cli.types.ts",
    "cli.parser.ts",
    "cli.schemas.ts",
    "cli.parley.ts",
    TS_MANIFEST_FILENAME,
];

const RUST_OUTPUT_FILES: [&str; 2] = [RUST_MODULE_FILENAME, RUST_MANIFEST_FILENAME];

#[test]
fn gh_wait_sdl_matches_corpus_canon_contract() {
    let (lowered, _) = lower_gh_wait_sdl();
    let corpus_path = repo_root()
        .join("corpus")
        .join("cli-v1")
        .join("canon")
        .join("positive")
        .join("gh-wait.canon.json");
    let corpus_json = fs::read_to_string(&corpus_path).expect("read gh-wait.canon.json");
    let corpus_canon: CanonV1 =
        serde_json::from_str(&corpus_json).expect("parse gh-wait.canon.json");
    let corpus_canon = validate_canon(&corpus_canon).expect("validate gh-wait.canon.json");

    // WesleyIR does not yet carry schema-level descriptions (RFC 0001 §2.3).
    // Every other tool field, command, flag, positional, result, and type must match identically.
    assert_eq!(lowered.format, corpus_canon.format);
    assert_eq!(lowered.profile, corpus_canon.profile);
    assert_eq!(lowered.tool.name, corpus_canon.tool.name);
    assert_eq!(lowered.tool.version, corpus_canon.tool.version);
    assert_eq!(lowered.tool.intent, corpus_canon.tool.intent);
    assert_eq!(lowered.commands, corpus_canon.commands);
    assert_eq!(lowered.results, corpus_canon.results);
    assert_eq!(lowered.types, corpus_canon.types);
}

#[test]
fn committed_gh_wait_rust_and_typescript_outputs_match_fresh_generation_and_share_fingerprint() {
    let (canon, source_digest) = lower_gh_wait_sdl();
    let expected_fingerprint = fingerprint_v1(&canon).expect("fingerprint CanonV1");

    let rust_meta = RustProvenanceMetadata {
        source_digest: Some(source_digest.clone()),
        l1_digest: None,
        corpus_digest: None,
    };
    let ts_meta = TsProvenanceMetadata {
        source_digest: Some(source_digest.clone()),
        l1_digest: None,
        corpus_digest: None,
    };
    let ts_options = TypeScriptEmitOptions {
        zod: false,
        parley_vous: true,
    };

    let fresh_dir = TempDir::new().expect("create temp dir");
    let fresh_rust_dir = fresh_dir.path().join("rust");
    let fresh_ts_dir = fresh_dir.path().join("typescript");

    let fresh_rust_manifest =
        emit_rust_to_dir(&canon, Target::ParleyVous, &fresh_rust_dir, &rust_meta)
            .expect("emit fresh Rust output");
    let fresh_ts_manifest = emit_ts_to_dir(&canon, &fresh_ts_dir, ts_options, &ts_meta)
        .expect("emit fresh TypeScript output");

    assert_eq!(fresh_rust_manifest.canon_fingerprint, expected_fingerprint);
    assert_eq!(fresh_ts_manifest.canon_fingerprint, expected_fingerprint);
    assert_eq!(
        fresh_rust_manifest.canon_fingerprint,
        fresh_ts_manifest.canon_fingerprint
    );

    let committed_rust_dir = examples_dir().join("rust");
    let committed_ts_dir = examples_dir().join("typescript");

    // Verify committed Rust directory via offline check_dir AND byte-for-byte comparison.
    check_rust_dir(&canon, Target::ParleyVous, &committed_rust_dir, &rust_meta)
        .expect("committed examples/gh-wait/rust/ must pass wesley_cli_rust::check_dir");

    for file in RUST_OUTPUT_FILES {
        let committed = fs::read(committed_rust_dir.join(file))
            .unwrap_or_else(|err| panic!("missing committed examples/gh-wait/rust/{file}: {err}"));
        let fresh = fs::read(fresh_rust_dir.join(file))
            .unwrap_or_else(|err| panic!("missing fresh rust/{file}: {err}"));
        assert_eq!(
            committed, fresh,
            "examples/gh-wait/rust/{file} drifted from fresh wesley-cli-rust output"
        );
    }

    // Verify committed TypeScript directory byte-for-byte against fresh generation.
    for file in TS_OUTPUT_FILES {
        let committed = fs::read(committed_ts_dir.join(file)).unwrap_or_else(|err| {
            panic!("missing committed examples/gh-wait/typescript/{file}: {err}")
        });
        let fresh = fs::read(fresh_ts_dir.join(file))
            .unwrap_or_else(|err| panic!("missing fresh typescript/{file}: {err}"));
        assert_eq!(
            committed, fresh,
            "examples/gh-wait/typescript/{file} drifted from fresh wesley-cli-typescript output"
        );
    }

    // Parse committed provenance manifests and confirm identical canonFingerprint + sourceDigest.
    let committed_rust_manifest: RustProvenanceManifest = serde_json::from_slice(
        &fs::read(committed_rust_dir.join(RUST_MANIFEST_FILENAME))
            .expect("read committed Rust provenance manifest"),
    )
    .expect("parse committed Rust provenance manifest");
    let committed_ts_manifest: TsProvenanceManifest = serde_json::from_slice(
        &fs::read(committed_ts_dir.join(TS_MANIFEST_FILENAME))
            .expect("read committed TypeScript provenance manifest"),
    )
    .expect("parse committed TypeScript provenance manifest");

    assert_eq!(
        committed_rust_manifest.canon_fingerprint,
        expected_fingerprint
    );
    assert_eq!(
        committed_ts_manifest.canon_fingerprint,
        expected_fingerprint
    );
    assert_eq!(
        committed_rust_manifest.source_digest.as_deref(),
        Some(source_digest.as_str())
    );
    assert_eq!(
        committed_ts_manifest.source_digest.as_deref(),
        Some(source_digest.as_str())
    );
    assert!(committed_rust_manifest.modes.parley_vous);
    assert!(committed_ts_manifest.modes.parley_vous);
    assert!(!committed_ts_manifest.modes.zod);
}

#[test]
#[ignore = "run explicitly with --ignored to regenerate examples/gh-wait/{rust,typescript}"]
fn regenerate_gh_wait_examples() {
    let (canon, source_digest) = lower_gh_wait_sdl();
    let rust_meta = RustProvenanceMetadata {
        source_digest: Some(source_digest.clone()),
        l1_digest: None,
        corpus_digest: None,
    };
    let ts_meta = TsProvenanceMetadata {
        source_digest: Some(source_digest),
        l1_digest: None,
        corpus_digest: None,
    };
    let ts_options = TypeScriptEmitOptions {
        zod: false,
        parley_vous: true,
    };

    emit_rust_to_dir(
        &canon,
        Target::ParleyVous,
        &examples_dir().join("rust"),
        &rust_meta,
    )
    .expect("emit examples/gh-wait/rust");
    emit_ts_to_dir(
        &canon,
        &examples_dir().join("typescript"),
        ts_options,
        &ts_meta,
    )
    .expect("emit examples/gh-wait/typescript");
}
