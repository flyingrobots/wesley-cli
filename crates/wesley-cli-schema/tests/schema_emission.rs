//! RED -> GREEN behavioral tests for `wesley-cli-schema` (RFC 0001 §6.1).

use serde_json::{Value, json};
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_schema::{DRAFT_2020_12_SCHEMA, SchemaError, emit_schemas};

const QW_CANON_JSON: &str = include_str!("fixtures/qw.canon.json");

fn load_qw() -> CanonV1 {
    decode_strict_json(QW_CANON_JSON).expect("qw.canon.json must decode")
}

fn compile_2020_12(schema: &Value) -> jsonschema::Validator {
    assert_eq!(
        schema.get("$schema").and_then(Value::as_str),
        Some(DRAFT_2020_12_SCHEMA),
        "schema must declare Draft 2020-12 $schema URI"
    );
    assert!(
        jsonschema::draft202012::meta::is_valid(schema),
        "schema must be valid Draft 2020-12: {schema}"
    );
    jsonschema::draft202012::new(schema).expect("schema must compile under Draft 2020-12")
}

fn extended_canon() -> CanonV1 {
    let raw = json!({
        "format": "wesley.cli.canon/v1",
        "profile": "cli/v1",
        "tool": {
            "name": "probe",
            "version": "1.0.0",
            "intent": "Test extended schema semantics"
        },
        "commands": [
            {
                "id": "run",
                "path": ["run"],
                "argsType": "RunArgs",
                "intent": "Run probe",
                "idempotent": false,
                "network": false,
                "positionals": [
                    {
                        "index": 0,
                        "rest": false,
                        "name": "count",
                        "type": { "kind": "SCALAR", "name": "Int", "list": false, "required": true }
                    }
                ],
                "flags": [
                    {
                        "long": "--alpha",
                        "name": "alpha",
                        "type": { "kind": "SCALAR", "name": "String", "list": false, "required": false }
                    },
                    {
                        "long": "--beta",
                        "name": "beta",
                        "type": { "kind": "SCALAR", "name": "String", "list": false, "required": false }
                    },
                    {
                        "long": "--gamma",
                        "name": "gamma",
                        "type": { "kind": "SCALAR", "name": "String", "list": false, "required": false }
                    },
                    {
                        "long": "--tags",
                        "name": "tags",
                        "type": { "kind": "SCALAR", "name": "Int", "list": true, "required": false }
                    },
                    {
                        "long": "--verbose",
                        "name": "verbose",
                        "type": { "kind": "SCALAR", "name": "Boolean", "list": false, "required": false }
                    }
                ],
                "exclusiveGroups": [
                    {
                        "group": "mode",
                        "members": ["alpha", "beta", "gamma"]
                    }
                ],
                "emits": [
                    { "id": "probe.run.result", "version": "1.0.0" }
                ]
            }
        ],
        "results": [
            {
                "id": "probe.run.result",
                "version": "1.0.0",
                "rootType": "RunResult"
            }
        ],
        "types": [
            {
                "kind": "ENUM",
                "name": "Status",
                "values": [{ "name": "ERR" }, { "name": "OK" }]
            },
            {
                "kind": "OBJECT",
                "name": "ChildInfo",
                "fields": [
                    {
                        "name": "code",
                        "type": { "kind": "SCALAR", "name": "Int", "nullable": true }
                    },
                    {
                        "name": "label",
                        "type": { "kind": "SCALAR", "name": "String", "nullable": false }
                    }
                ]
            },
            {
                "kind": "OBJECT",
                "name": "RunResult",
                "fields": [
                    {
                        "name": "child",
                        "type": { "kind": "OBJECT", "name": "ChildInfo", "nullable": true }
                    },
                    {
                        "name": "matrix",
                        "type": {
                            "kind": "LIST",
                            "nullable": false,
                            "element": {
                                "kind": "LIST",
                                "nullable": true,
                                "element": { "kind": "SCALAR", "name": "String", "nullable": true }
                            }
                        }
                    },
                    {
                        "name": "note",
                        "type": { "kind": "SCALAR", "name": "String", "nullable": true }
                    },
                    {
                        "name": "status",
                        "type": { "kind": "ENUM", "name": "Status", "nullable": true }
                    }
                ]
            }
        ]
    });
    decode_strict_json(&raw.to_string()).expect("extended canon must decode")
}

#[test]
fn qw_schemas_are_valid_draft_2020_12_and_deterministic() {
    let canon = load_qw();
    let bundle_a = emit_schemas(&canon).expect("emit_schemas must succeed");
    let bundle_b = emit_schemas(&canon).expect("emit_schemas must be deterministic");

    assert_eq!(bundle_a, bundle_b);
    assert_eq!(
        serde_json::to_string(&bundle_a.invocation).expect("serialize"),
        serde_json::to_string(&bundle_b.invocation).expect("serialize")
    );

    assert!(bundle_a.commands.contains_key("install"));
    assert!(bundle_a.commands.contains_key("warpspace.verify"));
    assert_eq!(bundle_a.commands.len(), 2);
    assert_eq!(bundle_a.results.len(), 1);

    for schema in bundle_a.commands.values() {
        let _ = compile_2020_12(schema);
    }
    let _ = compile_2020_12(&bundle_a.invocation);
    for res in &bundle_a.results {
        let _ = compile_2020_12(&res.schema);
    }
}

#[test]
fn command_args_closed_objects_and_exclusive_groups() {
    let canon = load_qw();
    let bundle = emit_schemas(&canon).expect("emit_schemas");
    let install = compile_2020_12(&bundle.commands["install"]);

    // Valid: neither exclusive member present.
    assert!(install.is_valid(&json!({
        "allowDirty": false,
        "skipSync": false,
        "quiet": false
    })));

    // Valid: one exclusive member present.
    assert!(install.is_valid(&json!({
        "allowDirty": true,
        "skipSync": false,
        "quiet": true,
        "manifestPos": "a.graphql"
    })));
    assert!(install.is_valid(&json!({
        "allowDirty": false,
        "skipSync": true,
        "quiet": false,
        "manifestFlag": "b.graphql"
    })));

    // Invalid: both exclusive members present.
    assert!(!install.is_valid(&json!({
        "allowDirty": false,
        "skipSync": false,
        "quiet": false,
        "manifestPos": "a.graphql",
        "manifestFlag": "b.graphql"
    })));

    // Invalid: unknown extra property (additionalProperties: false).
    assert!(!install.is_valid(&json!({
        "allowDirty": false,
        "skipSync": false,
        "quiet": false,
        "extra": 1
    })));

    // Invalid: missing required Boolean field (no default materialization).
    assert!(!install.is_valid(&json!({
        "allowDirty": false,
        "skipSync": false
    })));
}

#[test]
fn three_way_exclusive_group_rejects_every_pair() {
    let canon = extended_canon();
    let bundle = emit_schemas(&canon).expect("emit_schemas");
    let run = compile_2020_12(&bundle.commands["run"]);

    assert!(run.is_valid(&json!({ "count": 1 })));
    assert!(run.is_valid(&json!({ "count": 1, "alpha": "a" })));
    assert!(run.is_valid(&json!({ "count": 1, "beta": "b" })));
    assert!(run.is_valid(&json!({ "count": 1, "gamma": "g" })));

    assert!(!run.is_valid(&json!({ "count": 1, "alpha": "a", "beta": "b" })));
    assert!(!run.is_valid(&json!({ "count": 1, "alpha": "a", "gamma": "g" })));
    assert!(!run.is_valid(&json!({ "count": 1, "beta": "b", "gamma": "g" })));
    assert!(!run.is_valid(&json!({ "count": 1, "alpha": "a", "beta": "b", "gamma": "g" })));
}

#[test]
fn min_items_one_lists_and_enum_membership() {
    let canon = load_qw();
    let bundle = emit_schemas(&canon).expect("emit_schemas");
    let verify = compile_2020_12(&bundle.commands["warpspace.verify"]);

    assert!(verify.is_valid(&json!({
        "mode": "FAST",
        "roots": ["."]
    })));
    assert!(verify.is_valid(&json!({
        "mode": "FULL",
        "roots": ["a", "b"]
    })));

    // Empty list rejected (minItems: 1).
    assert!(!verify.is_valid(&json!({
        "mode": "FAST",
        "roots": []
    })));

    // Invalid enum member rejected.
    assert!(!verify.is_valid(&json!({
        "mode": "SLOW",
        "roots": ["."]
    })));
}

#[test]
fn int_32_bounds_and_optional_boolean_literal_true() {
    let canon = extended_canon();
    let bundle = emit_schemas(&canon).expect("emit_schemas");
    let run = compile_2020_12(&bundle.commands["run"]);

    // 32-bit signed Int boundaries.
    assert!(run.is_valid(&json!({ "count": -2_147_483_648_i64 })));
    assert!(run.is_valid(&json!({ "count": 2_147_483_647_i64 })));
    assert!(!run.is_valid(&json!({ "count": -2_147_483_649_i64 })));
    assert!(!run.is_valid(&json!({ "count": 2_147_483_648_i64 })));
    assert!(!run.is_valid(&json!({ "count": 1.5 })));

    // List of Int also enforces 32-bit bounds and minItems: 1.
    assert!(run.is_valid(&json!({ "count": 0, "tags": [1, -2] })));
    assert!(!run.is_valid(&json!({ "count": 0, "tags": [] })));
    assert!(!run.is_valid(&json!({ "count": 0, "tags": [2_147_483_648_i64] })));

    // Optional Boolean switch is literal true when present.
    assert!(run.is_valid(&json!({ "count": 0, "verbose": true })));
    assert!(!run.is_valid(&json!({ "count": 0, "verbose": false })));
}

#[test]
fn tagged_invocation_one_of_union() {
    let canon = load_qw();
    let bundle = emit_schemas(&canon).expect("emit_schemas");
    let invocation = compile_2020_12(&bundle.invocation);

    assert!(invocation.is_valid(&json!({
        "command": "install",
        "args": {
            "allowDirty": false,
            "skipSync": false,
            "quiet": false
        }
    })));

    assert!(invocation.is_valid(&json!({
        "command": "warpspace.verify",
        "args": {
            "mode": "FAST",
            "roots": ["."]
        }
    })));

    // Unknown command tag rejected.
    assert!(!invocation.is_valid(&json!({
        "command": "unknown",
        "args": {}
    })));

    // Mismatched command tag and args rejected.
    assert!(!invocation.is_valid(&json!({
        "command": "install",
        "args": {
            "mode": "FAST",
            "roots": ["."]
        }
    })));

    // Extra top-level property rejected.
    assert!(!invocation.is_valid(&json!({
        "command": "install",
        "args": {
            "allowDirty": false,
            "skipSync": false,
            "quiet": false
        },
        "extra": true
    })));
}

#[test]
fn closed_result_schemas_with_nullability_and_nested_refs() {
    let qw = load_qw();
    let qw_bundle = emit_schemas(&qw).expect("emit_schemas");
    let install_res = &qw_bundle.results[0];
    assert_eq!(install_res.id, "qw.install.result");
    assert_eq!(install_res.version, "1.0.0");
    assert_eq!(install_res.root_type, "InstallResult");

    let install_validator = compile_2020_12(&install_res.schema);
    assert!(install_validator.is_valid(&json!({
        "kind": "install",
        "lockPath": "warp.lock",
        "manifestPath": "warp.toml",
        "ok": true,
        "root": "."
    })));
    assert!(!install_validator.is_valid(&json!({
        "kind": "install",
        "lockPath": "warp.lock",
        "manifestPath": "warp.toml",
        "ok": true,
        "root": ".",
        "extra": 123
    })));
    assert!(!install_validator.is_valid(&json!({
        "kind": "install",
        "lockPath": "warp.lock",
        "manifestPath": "warp.toml",
        "ok": true
    })));

    // Extended result: nullable fields must still be present (may be null),
    // nested objects are closed, lists may be empty, nested list nullability preserved.
    let ext = extended_canon();
    let ext_bundle = emit_schemas(&ext).expect("emit_schemas");
    let run_validator = compile_2020_12(&ext_bundle.results[0].schema);

    assert!(run_validator.is_valid(&json!({
        "child": null,
        "matrix": [],
        "note": null,
        "status": null
    })));
    assert!(run_validator.is_valid(&json!({
        "child": { "code": null, "label": "ok" },
        "matrix": [null, ["a", null]],
        "note": "hello",
        "status": "OK"
    })));

    // Omitting a nullable field is invalid (all output fields are required).
    assert!(!run_validator.is_valid(&json!({
        "child": null,
        "matrix": [],
        "note": null
    })));

    // Nested object rejects unknown fields and out-of-range Int.
    assert!(!run_validator.is_valid(&json!({
        "child": { "code": 2_147_483_648_i64, "label": "bad" },
        "matrix": [],
        "note": null,
        "status": null
    })));
    assert!(!run_validator.is_valid(&json!({
        "child": { "code": 1, "label": "ok", "extra": true },
        "matrix": [],
        "note": null,
        "status": null
    })));
}

#[test]
fn invalid_canon_is_rejected() {
    let mut canon = load_qw();
    canon.format = "wesley.cli.canon/v999".to_owned();
    let err = emit_schemas(&canon).expect_err("invalid format must fail");
    assert!(matches!(err, SchemaError::InvalidCanon(_)));
}
