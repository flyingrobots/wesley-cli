//! Single-parse SDL lowering and multi-target generation/checking orchestration.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use thiserror::Error;
use wesley_cli_canon::{CanonError, CanonV1, fingerprint_v1};
use wesley_cli_lowering::{LoweringError, lower_ir};
use wesley_cli_rust::{
    Error as RustEmitError, RustProvenanceMetadata, Target as RustTarget,
    check_dir as check_rust_dir, emit_to_dir as emit_rust_to_dir,
};
use wesley_cli_typescript::{
    ProvenanceMetadata as TsProvenanceMetadata, TypeScriptEmitError, TypeScriptEmitOptions,
    check_dir as check_ts_dir, emit_to_dir as emit_ts_to_dir,
};
use wesley_core::{WesleyError, lower_schema_sdl};

use crate::cli::{RunOptions, TargetKind};

/// Shared metadata reported by both `generate` and `check` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunSummary {
    /// Target that was emitted or verified.
    pub(crate) target: TargetKind,
    /// Destination directory.
    pub(crate) out_dir: PathBuf,
    /// JCS-canonicalized `wesley.cli.canon/v1` fingerprint.
    pub(crate) canon_fingerprint: String,
    /// SHA-256 hex digest of raw input schema bytes.
    pub(crate) source_digest: String,
    /// Whether `--parley-vous` was enabled.
    pub(crate) parley_vous: bool,
    /// Whether `--zod` was enabled.
    pub(crate) zod: bool,
}

/// Summary returned after a successful `generate` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GenerateReport {
    /// Shared target, digest, and mode summary.
    pub(crate) summary: RunSummary,
    /// Sorted relative paths of generated output files (excluding `cli.provenance.json`).
    pub(crate) outputs: Vec<String>,
}

/// Summary returned after a successful `check` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckReport {
    /// Shared target, digest, and mode summary.
    pub(crate) summary: RunSummary,
}

/// Errors produced during SDL loading, lowering, target emission, or drift checking.
#[derive(Debug, Error)]
pub(crate) enum RunError {
    /// Failed to read the input schema file.
    #[error("failed to read schema `{path}`: {source}")]
    ReadSchema {
        /// Path that failed to read.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Input schema file was not valid UTF-8.
    #[error("schema `{path}` is not valid UTF-8: {source}")]
    InvalidUtf8 {
        /// Path that failed UTF-8 decoding.
        path: PathBuf,
        /// Underlying UTF-8 error.
        source: std::string::FromUtf8Error,
    },
    /// `wesley-core` failed to parse or lower SDL into Wesley L1 IR.
    #[error("failed to parse Wesley SDL `{path}`: {source}")]
    Core {
        /// Schema path being parsed.
        path: PathBuf,
        /// Underlying Wesley core error.
        source: WesleyError,
    },
    /// `wesley-cli-lowering` failed to lower L1 IR into `CanonV1`.
    #[error("failed to lower `{path}` to wesley.cli.canon/v1: {source}")]
    Lowering {
        /// Schema path being lowered.
        path: PathBuf,
        /// Underlying lowering error.
        source: LoweringError,
    },
    /// Canon fingerprinting failed.
    #[error("failed to fingerprint wesley.cli.canon/v1: {0}")]
    Canon(#[from] CanonError),
    /// Rust target emission or checking failed.
    #[error("rust target failed: {0}")]
    Rust(#[from] RustEmitError),
    /// TypeScript target emission or checking failed.
    #[error("typescript target failed: {0}")]
    TypeScript(#[from] TypeScriptEmitError),
}

struct LoweredSchema {
    canon: CanonV1,
    canon_fingerprint: String,
    source_digest: String,
}

fn load_and_lower(schema_path: &Path) -> Result<LoweredSchema, RunError> {
    let raw_bytes = fs::read(schema_path).map_err(|source| RunError::ReadSchema {
        path: schema_path.to_path_buf(),
        source,
    })?;
    let source_digest = sha256_hex(&raw_bytes);
    let sdl = String::from_utf8(raw_bytes).map_err(|source| RunError::InvalidUtf8 {
        path: schema_path.to_path_buf(),
        source,
    })?;
    let ir = lower_schema_sdl(&sdl).map_err(|source| RunError::Core {
        path: schema_path.to_path_buf(),
        source,
    })?;
    let canon = lower_ir(&ir).map_err(|source| RunError::Lowering {
        path: schema_path.to_path_buf(),
        source,
    })?;
    let canon_fingerprint = fingerprint_v1(&canon)?;
    Ok(LoweredSchema {
        canon,
        canon_fingerprint,
        source_digest,
    })
}

/// Runs `wesley-cli generate` for the validated options.
pub(crate) fn run_generate(opts: &RunOptions) -> Result<GenerateReport, RunError> {
    let lowered = load_and_lower(&opts.schema_path)?;
    let outputs = match opts.target {
        TargetKind::Rust => {
            let target = rust_target(opts.parley_vous);
            let metadata = RustProvenanceMetadata {
                source_digest: Some(lowered.source_digest.clone()),
                l1_digest: None,
                corpus_digest: None,
            };
            let manifest = emit_rust_to_dir(&lowered.canon, target, &opts.out_dir, &metadata)?;
            manifest.outputs.into_iter().map(|e| e.path).collect()
        }
        TargetKind::TypeScript => {
            let ts_opts = TypeScriptEmitOptions {
                zod: opts.zod,
                parley_vous: opts.parley_vous,
            };
            let metadata = TsProvenanceMetadata {
                source_digest: Some(lowered.source_digest.clone()),
                l1_digest: None,
                corpus_digest: None,
            };
            let manifest = emit_ts_to_dir(&lowered.canon, &opts.out_dir, ts_opts, &metadata)?;
            manifest.outputs.into_iter().map(|e| e.path).collect()
        }
    };

    Ok(GenerateReport {
        summary: RunSummary {
            target: opts.target,
            out_dir: opts.out_dir.clone(),
            canon_fingerprint: lowered.canon_fingerprint,
            source_digest: lowered.source_digest,
            parley_vous: opts.parley_vous,
            zod: opts.zod,
        },
        outputs,
    })
}

/// Runs `wesley-cli check` offline without mutating `--out-dir`.
pub(crate) fn run_check(opts: &RunOptions) -> Result<CheckReport, RunError> {
    let lowered = load_and_lower(&opts.schema_path)?;
    match opts.target {
        TargetKind::Rust => {
            let target = rust_target(opts.parley_vous);
            let metadata = RustProvenanceMetadata {
                source_digest: Some(lowered.source_digest.clone()),
                l1_digest: None,
                corpus_digest: None,
            };
            check_rust_dir(&lowered.canon, target, &opts.out_dir, &metadata)?;
        }
        TargetKind::TypeScript => {
            let ts_opts = TypeScriptEmitOptions {
                zod: opts.zod,
                parley_vous: opts.parley_vous,
            };
            let metadata = TsProvenanceMetadata {
                source_digest: Some(lowered.source_digest.clone()),
                l1_digest: None,
                corpus_digest: None,
            };
            check_ts_dir(&lowered.canon, &opts.out_dir, ts_opts, &metadata)?;
        }
    }

    Ok(CheckReport {
        summary: RunSummary {
            target: opts.target,
            out_dir: opts.out_dir.clone(),
            canon_fingerprint: lowered.canon_fingerprint,
            source_digest: lowered.source_digest,
            parley_vous: opts.parley_vous,
            zod: opts.zod,
        },
    })
}

fn rust_target(parley_vous: bool) -> RustTarget {
    if parley_vous {
        RustTarget::ParleyVous
    } else {
        RustTarget::Standalone
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}
