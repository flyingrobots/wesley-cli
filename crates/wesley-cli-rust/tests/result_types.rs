//! Integration tests for `wesley_cli_rust::emit_result_types` (RFC 0001 §6.1).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use std::{fs, process::Command};
use tempfile::tempdir;
use wesley_cli_canon::decode_strict_json;
use wesley_cli_rust::{Error, emit_result_types};

const QW_CANON_JSON: &str = include_str!("../../../corpus/cli-v1/canon/positive/qw.canon.json");
const QW_REORDERED_CANON_JSON: &str =
    include_str!("../../../corpus/cli-v1/canon/positive/qw-reordered.canon.json");

fn compile_and_run_witness(generated_source: &str, main_source: &str) {
    let dir = tempdir().unwrap();
    let gen_path = dir.path().join("generated.rs");
    let main_path = dir.path().join("main.rs");
    let lib_path = dir.path().join("libgenerated.rlib");
    let exe_path = dir.path().join("witness");

    fs::write(&gen_path, generated_source).unwrap();
    fs::write(&main_path, main_source).unwrap();

    // Verify generated module compiles standalone with std-only and -Dwarnings.
    let lib_out = Command::new("rustc")
        .current_dir(dir.path())
        .args([
            "--crate-type=lib",
            "--edition=2024",
            "-Dwarnings",
            "generated.rs",
            "-o",
        ])
        .arg(&lib_path)
        .output()
        .unwrap();
    assert!(
        lib_out.status.success(),
        "standalone rustc failed:\n{}\n--- source ---\n{}",
        String::from_utf8_lossy(&lib_out.stderr),
        generated_source,
    );

    // Compile and execute the witness binary that constructs and pattern-matches types.
    let bin_out = Command::new("rustc")
        .current_dir(dir.path())
        .args(["--edition=2024", "-Dwarnings", "main.rs", "-o"])
        .arg(&exe_path)
        .output()
        .unwrap();
    assert!(
        bin_out.status.success(),
        "witness rustc failed:\n{}\n--- source ---\n{}",
        String::from_utf8_lossy(&bin_out.stderr),
        generated_source,
    );

    let run_out = Command::new(&exe_path).output().unwrap();
    assert!(
        run_out.status.success(),
        "witness execution failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr),
    );
}

#[test]
fn qw_canon_emits_install_result_and_result_ref_identity() {
    let canon = decode_strict_json(QW_CANON_JSON).unwrap();
    let source = emit_result_types(&canon).unwrap();

    // VerifyMode is only used by CLI args, not reachable from any @cliResult root.
    assert!(
        !source.contains("enum VerifyMode"),
        "unreachable arg-only enum should not be emitted:\n{source}"
    );

    // Oracle: corpus/cli-v1/canon/positive/qw.canon.json InstallResult & qw.install.result@1.0.0.
    let witness = r#"
pub mod generated;
use generated::{InstallResult, ResultRef};

fn main() {
    assert_eq!(
        InstallResult::RESULT_REF,
        ResultRef {
            id: "qw.install.result",
            version: "1.0.0",
        }
    );

    let result = InstallResult {
        kind: String::from("install"),
        lock_path: String::from("/tmp/ws.lock"),
        manifest_path: String::from("/tmp/ws.toml"),
        ok: true,
        root: String::from("/tmp"),
    };

    let InstallResult {
        kind,
        lock_path,
        manifest_path,
        ok,
        root,
    } = result;

    assert_eq!(kind, "install");
    assert_eq!(lock_path, "/tmp/ws.lock");
    assert_eq!(manifest_path, "/tmp/ws.toml");
    assert!(ok);
    assert_eq!(root, "/tmp");
}
"#;

    compile_and_run_witness(&source, witness);
}

#[test]
fn nested_objects_enums_nullable_fields_and_nested_lists_compile_with_std_only() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "nested",
    "version": "1.0.0",
    "intent": "Exercise nested result types"
  },
  "commands": [
    {
      "id": "alpha",
      "path": ["alpha"],
      "argsType": "AlphaArgs",
      "intent": "Emit complex report",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [
        { "id": "nested.report", "version": "1.2.3" },
        { "id": "nested.summary", "version": "2.0.0" }
      ]
    },
    {
      "id": "beta",
      "path": ["beta"],
      "argsType": "BetaArgs",
      "intent": "Share summary result",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [
        { "id": "nested.summary", "version": "2.0.0" }
      ]
    }
  ],
  "results": [
    {
      "id": "nested.report",
      "version": "1.2.3",
      "rootType": "ReportResult"
    },
    {
      "id": "nested.summary",
      "version": "2.0.0",
      "rootType": "SummaryResult"
    }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "ReportResult",
      "description": "Top-level report payload.",
      "fields": [
        {
          "name": "matrix",
          "type": {
            "kind": "LIST",
            "nullable": true,
            "element": {
              "kind": "LIST",
              "nullable": false,
              "element": { "kind": "SCALAR", "name": "String", "nullable": true }
            }
          }
        },
        {
          "name": "maybeChild",
          "type": { "kind": "OBJECT", "name": "ChildNode", "nullable": true }
        },
        {
          "name": "maybeStatus",
          "type": { "kind": "ENUM", "name": "RunStatus", "nullable": true }
        },
        {
          "name": "optionalInts",
          "type": {
            "kind": "LIST",
            "nullable": true,
            "element": { "kind": "SCALAR", "name": "Int", "nullable": true }
          }
        },
        {
          "name": "requiredChild",
          "type": { "kind": "OBJECT", "name": "ChildNode", "nullable": false }
        },
        {
          "name": "shared",
          "type": { "kind": "OBJECT", "name": "SharedMeta", "nullable": false }
        },
        {
          "name": "status",
          "type": { "kind": "ENUM", "name": "RunStatus", "nullable": false }
        }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "SummaryResult",
      "fields": [
        {
          "name": "count",
          "type": { "kind": "SCALAR", "name": "Int", "nullable": false }
        },
        {
          "name": "items",
          "type": {
            "kind": "LIST",
            "nullable": false,
            "element": { "kind": "OBJECT", "name": "SharedMeta", "nullable": true }
          }
        }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "ChildNode",
      "fields": [
        {
          "name": "active",
          "type": { "kind": "SCALAR", "name": "Boolean", "nullable": true }
        },
        {
          "name": "label",
          "type": { "kind": "SCALAR", "name": "String", "nullable": true }
        }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "SharedMeta",
      "fields": [
        {
          "name": "tag",
          "type": { "kind": "SCALAR", "name": "String", "nullable": false }
        }
      ]
    },
    {
      "kind": "ENUM",
      "name": "RunStatus",
      "values": [
        { "name": "OK" },
        { "name": "IN_PROGRESS" },
        { "name": "FAILED" }
      ]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let source = emit_result_types(&canon).unwrap();

    // Oracle: RFC 0001 §6.1 closed result object model with exact nullability.
    let witness = r#"
pub mod generated;
use generated::{ChildNode, ReportResult, ResultRef, RunStatus, SharedMeta, SummaryResult};

fn main() {
    assert_eq!(
        ReportResult::RESULT_REF,
        ResultRef { id: "nested.report", version: "1.2.3" }
    );
    assert_eq!(
        SummaryResult::RESULT_REF,
        ResultRef { id: "nested.summary", version: "2.0.0" }
    );

    assert_eq!(RunStatus::Ok.as_str(), "OK");
    assert_eq!(RunStatus::InProgress.as_str(), "IN_PROGRESS");
    assert_eq!(RunStatus::Failed.as_str(), "FAILED");

    let matrix: Option<Vec<Vec<Option<String>>>> =
        Some(vec![vec![Some(String::from("a")), None], vec![]]);
    let optional_ints: Option<Vec<Option<i32>>> = Some(vec![Some(1), None, Some(-42)]);

    let report = ReportResult {
        matrix,
        maybe_child: None,
        maybe_status: Some(RunStatus::InProgress),
        optional_ints,
        required_child: ChildNode {
            active: Some(true),
            label: None,
        },
        shared: SharedMeta {
            tag: String::from("v1"),
        },
        status: RunStatus::Ok,
    };

    let ReportResult {
        matrix: m,
        maybe_child,
        maybe_status,
        optional_ints: ints,
        required_child: ChildNode { active, label },
        shared: SharedMeta { tag },
        status,
    } = report;

    assert!(m.is_some());
    assert!(maybe_child.is_none());
    assert_eq!(maybe_status, Some(RunStatus::InProgress));
    assert_eq!(ints, Some(vec![Some(1), None, Some(-42)]));
    assert_eq!(active, Some(true));
    assert!(label.is_none());
    assert_eq!(tag, "v1");
    assert_eq!(status, RunStatus::Ok);

    let summary = SummaryResult {
        count: 2,
        items: vec![Some(SharedMeta { tag: String::from("x") }), None],
    };
    assert_eq!(summary.count, 2);
    assert_eq!(summary.items.len(), 2);
}
"#;

    compile_and_run_witness(&source, witness);
}

#[test]
fn rust_keyword_fields_are_raw_escaped_and_compile() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "kw",
    "version": "1.0.0",
    "intent": "Exercise Rust keyword escaping"
  },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run command",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [{ "id": "kw.out", "version": "1.0.0" }]
    }
  ],
  "results": [
    { "id": "kw.out", "version": "1.0.0", "rootType": "KeywordResult" }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "KeywordResult",
      "fields": [
        { "name": "async", "type": { "kind": "SCALAR", "name": "Boolean", "nullable": false } },
        { "name": "gen", "type": { "kind": "SCALAR", "name": "Int", "nullable": false } },
        { "name": "match", "type": { "kind": "SCALAR", "name": "String", "nullable": false } },
        { "name": "ref", "type": { "kind": "SCALAR", "name": "String", "nullable": true } },
        { "name": "type", "type": { "kind": "SCALAR", "name": "String", "nullable": false } }
      ]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let source = emit_result_types(&canon).unwrap();

    let witness = r#"
pub mod generated;
use generated::KeywordResult;

fn main() {
    let value = KeywordResult {
        r#async: true,
        r#gen: 2024,
        r#match: String::from("ok"),
        r#ref: None,
        r#type: String::from("event"),
    };
    let KeywordResult {
        r#async,
        r#gen,
        r#match,
        r#ref,
        r#type,
    } = value;
    assert!(r#async);
    assert_eq!(r#gen, 2024);
    assert_eq!(r#match, "ok");
    assert!(r#ref.is_none());
    assert_eq!(r#type, "event");
}
"#;

    compile_and_run_witness(&source, witness);
}

#[test]
fn unescapable_rust_keyword_field_is_rejected() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "badkw",
    "version": "1.0.0",
    "intent": "Reject unescapable Rust keyword"
  },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run command",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [{ "id": "badkw.out", "version": "1.0.0" }]
    }
  ],
  "results": [
    { "id": "badkw.out", "version": "1.0.0", "rootType": "BadKeywordResult" }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "BadKeywordResult",
      "fields": [
        { "name": "self", "type": { "kind": "SCALAR", "name": "String", "nullable": false } }
      ]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let err = emit_result_types(&canon).unwrap_err();
    assert!(
        matches!(err, Error::InvalidIdentifier { ref name, .. } if name == "self"),
        "expected InvalidIdentifier for `self`, got: {err:?}"
    );
}

#[test]
fn colliding_field_names_after_snake_case_are_rejected() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "collide",
    "version": "1.0.0",
    "intent": "Reject snake_case field collision"
  },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run command",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [{ "id": "collide.out", "version": "1.0.0" }]
    }
  ],
  "results": [
    { "id": "collide.out", "version": "1.0.0", "rootType": "CollideResult" }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "CollideResult",
      "fields": [
        { "name": "lockPath", "type": { "kind": "SCALAR", "name": "String", "nullable": false } },
        { "name": "lock_path", "type": { "kind": "SCALAR", "name": "String", "nullable": false } }
      ]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let err = emit_result_types(&canon).unwrap_err();
    assert!(
        matches!(err, Error::InvalidIdentifier { .. }),
        "expected InvalidIdentifier on colliding fields, got: {err:?}"
    );
}

#[test]
fn colliding_generated_type_names_are_rejected() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "typecollide",
    "version": "1.0.0",
    "intent": "Reject duplicate generated Rust struct names"
  },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run command",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [{ "id": "typecollide.out", "version": "1.0.0" }]
    }
  ],
  "results": [
    { "id": "typecollide.out", "version": "1.0.0", "rootType": "OuterResult" }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "OuterResult",
      "fields": [
        { "name": "a", "type": { "kind": "OBJECT", "name": "FooBar", "nullable": false } },
        { "name": "b", "type": { "kind": "OBJECT", "name": "foo_bar", "nullable": false } }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "FooBar",
      "fields": [
        { "name": "x", "type": { "kind": "SCALAR", "name": "Int", "nullable": false } }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "foo_bar",
      "fields": [
        { "name": "y", "type": { "kind": "SCALAR", "name": "Int", "nullable": false } }
      ]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let err = emit_result_types(&canon).unwrap_err();
    assert!(
        matches!(err, Error::InvalidIdentifier { .. }),
        "expected InvalidIdentifier on colliding struct names, got: {err:?}"
    );
}

#[test]
fn reserved_result_ref_type_name_is_rejected() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "resref",
    "version": "1.0.0",
    "intent": "Reject ResultRef collision"
  },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run command",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [{ "id": "resref.out", "version": "1.0.0" }]
    }
  ],
  "results": [
    { "id": "resref.out", "version": "1.0.0", "rootType": "ResultRef" }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "ResultRef",
      "fields": [
        { "name": "x", "type": { "kind": "SCALAR", "name": "String", "nullable": false } }
      ]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let err = emit_result_types(&canon).unwrap_err();
    assert!(
        matches!(err, Error::InvalidIdentifier { ref name, .. } if name == "ResultRef"),
        "expected InvalidIdentifier for ResultRef collision, got: {err:?}"
    );
}

#[test]
fn emission_is_deterministic_across_reordered_canon() {
    let a = decode_strict_json(QW_CANON_JSON).unwrap();
    let b = decode_strict_json(QW_REORDERED_CANON_JSON).unwrap();

    let out_a = emit_result_types(&a).unwrap();
    let out_b = emit_result_types(&b).unwrap();

    assert_eq!(out_a, out_b);
    assert!(
        out_a.contains("pub struct InstallResult"),
        "expected InstallResult struct in deterministic output:\n{out_a}"
    );
}

#[test]
fn prelude_named_and_snake_case_result_types_compile_without_shadowing() {
    let fixture = r#"{
  "format": "wesley.cli.canon/v1",
  "profile": "cli/v1",
  "tool": {
    "name": "shadow",
    "version": "1.0.0",
    "intent": "Verify prelude qualification and non-UpperCamelCase mapping"
  },
  "commands": [
    {
      "id": "run",
      "path": ["run"],
      "argsType": "RunArgs",
      "intent": "Run command",
      "idempotent": true,
      "network": false,
      "positionals": [],
      "flags": [],
      "exclusiveGroups": [],
      "emits": [{ "id": "shadow.out", "version": "1.0.0" }]
    }
  ],
  "results": [
    { "id": "shadow.out", "version": "1.0.0", "rootType": "Option" }
  ],
  "types": [
    {
      "kind": "OBJECT",
      "name": "Option",
      "fields": [
        { "name": "label", "type": { "kind": "SCALAR", "name": "String", "nullable": true } },
        { "name": "items", "type": { "kind": "LIST", "element": { "kind": "OBJECT", "name": "Vec", "nullable": false }, "nullable": false } },
        { "name": "extra", "type": { "kind": "OBJECT", "name": "foo_bar", "nullable": true } },
        { "name": "tag", "type": { "kind": "ENUM", "name": "string", "nullable": false } }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "Vec",
      "fields": [
        { "name": "text", "type": { "kind": "SCALAR", "name": "String", "nullable": false } }
      ]
    },
    {
      "kind": "OBJECT",
      "name": "foo_bar",
      "fields": [
        { "name": "count", "type": { "kind": "SCALAR", "name": "Int", "nullable": false } }
      ]
    },
    {
      "kind": "ENUM",
      "name": "string",
      "values": [{ "name": "ALPHA" }]
    }
  ]
}"#;

    let canon = decode_strict_json(fixture).unwrap();
    let source = emit_result_types(&canon).unwrap();
    compile_and_run_witness(
        &source,
        r#"
pub mod generated;

fn main() {
    let val = generated::Option {
        label: Some("ok".to_owned()),
        items: vec![generated::Vec { text: "v".to_owned() }],
        extra: Some(generated::FooBar { count: 3 }),
        tag: generated::String::Alpha,
    };
    assert_eq!(val.label.as_deref(), Some("ok"));
    assert_eq!(val.items[0].text, "v");
    assert_eq!(val.extra.unwrap().count, 3);
    assert_eq!(val.tag.as_str(), "ALPHA");
}
"#,
    );
}
