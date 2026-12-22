//! Integration tests for `wesley-cli-lowering` (RFC 0001 §2.2, §3).
//!
//! Oracle (Testing Standard rule 6):
//! - Golden G0 `qw` canon and SHA-256 from `flyingrobots/wesley`
//!   `test/fixtures/cli-canon/qw.canon.{json,sha256}`.
//! - Semantic admission rules from RFC 0001 §3.1–§3.3.

use serde_json::json;
use wesley_cli_canon::{
    CanonError, CanonV1, FlagDefault, canonicalize_jcs, decode_strict_json, fingerprint_v1,
    validate_canon,
};
use wesley_cli_lowering::{LoweringError, lower_ir};
use wesley_ir::WesleyIR;

const QW_IR_JSON: &str = include_str!("fixtures/qw.ir.json");
const QW_CANON_JSON: &str = include_str!("fixtures/qw.canon.json");
const QW_CANON_SHA256: &str = include_str!("fixtures/qw.canon.sha256");

fn parse_ir(value: serde_json::Value) -> WesleyIR {
    serde_json::from_value(value).expect("fixture must deserialize as WesleyIR")
}

fn minimal_ir() -> serde_json::Value {
    json!({
        "version": "1.0.0",
        "schemaDirectives": {
            "cliTool": {
                "name": "demo",
                "version": "1.0.0",
                "intent": "Demo tool"
            }
        },
        "types": [
            {
                "name": "RunArgs",
                "kind": "INPUT_OBJECT",
                "directives": {
                    "cliCommand": {
                        "name": "run",
                        "intent": "Run demo",
                        "idempotent": true,
                        "network": false
                    }
                },
                "fields": []
            }
        ]
    })
}

#[test]
fn lowers_qw_l1_ir_to_expected_canon_and_sha256() {
    let ir: WesleyIR = serde_json::from_str(QW_IR_JSON).expect("qw.ir.json must parse");
    let mut lowered = lower_ir(&ir).expect("qw L1 IR must lower cleanly");

    let expected: CanonV1 = decode_strict_json(QW_CANON_JSON).expect("qw.canon.json must decode");

    // WesleyIR does not currently carry schema-level description (RFC 0001 §2.3),
    // so `lower_ir` must leave `tool.description` absent rather than inventing it.
    assert_eq!(lowered.tool.description, None);
    assert_eq!(lowered.tool.name, expected.tool.name);
    assert_eq!(lowered.tool.version, expected.tool.version);
    assert_eq!(lowered.tool.intent, expected.tool.intent);
    assert_eq!(lowered.commands, expected.commands);
    assert_eq!(lowered.results, expected.results);
    assert_eq!(lowered.types, expected.types);

    // Once the schema description is attached, JCS bytes and SHA-256 match G0 verbatim.
    lowered.tool.description = expected.tool.description.clone();
    let validated = validate_canon(&lowered).expect("canon must validate");
    let actual_bytes = canonicalize_jcs(&validated).expect("JCS canonicalization");
    let expected_bytes = canonicalize_jcs(&expected).expect("expected JCS canonicalization");
    assert_eq!(actual_bytes, expected_bytes);

    let actual_sha = fingerprint_v1(&validated).expect("SHA-256 fingerprint");
    assert_eq!(actual_sha, QW_CANON_SHA256.trim());
}

#[test]
fn rejects_missing_cli_tool_schema_directive() {
    let mut ir = minimal_ir();
    ir["schemaDirectives"] = json!({});
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(matches!(err, LoweringError::MissingCliTool), "got: {err}");
}

#[test]
fn rejects_unknown_schema_directive() {
    let mut ir = minimal_ir();
    ir["schemaDirectives"]["extra"] = json!({});
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::UnknownDirective { ref directive, .. } if directive == "extra"),
        "got: {err}"
    );
}

#[test]
fn rejects_cli_command_on_non_input_object() {
    let ir = json!({
        "version": "1.0.0",
        "schemaDirectives": {
            "cliTool": { "name": "demo", "version": "1.0.0", "intent": "Demo" }
        },
        "types": [
            {
                "name": "BadCmd",
                "kind": "OBJECT",
                "directives": {
                    "cliCommand": {
                        "name": "run",
                        "intent": "Run",
                        "idempotent": true,
                        "network": false
                    }
                },
                "fields": []
            }
        ]
    });
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::InvalidDirectiveTarget { ref directive, .. } if directive == "cliCommand"),
        "got: {err}"
    );
}

#[test]
fn rejects_cli_result_on_non_object() {
    let mut ir = minimal_ir();
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "BadResult",
        "kind": "INPUT_OBJECT",
        "directives": {
            "cliResult": { "id": "demo.bad", "version": "1.0.0" }
        },
        "fields": []
    }));
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::InvalidDirectiveTarget { ref directive, .. } if directive == "cliResult"),
        "got: {err}"
    );
}

#[test]
fn rejects_field_directives_on_non_command_type() {
    let mut ir = minimal_ir();
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "PlainInput",
        "kind": "INPUT_OBJECT",
        "directives": {},
        "fields": [
            {
                "name": "x",
                "type": { "base": "String", "nullable": true, "isList": false },
                "directives": { "flag": { "name": "--x" } }
            }
        ]
    }));
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::InvalidDirectiveTarget { ref directive, .. } if directive == "flag"),
        "got: {err}"
    );
}

#[test]
fn rejects_directive_definition_with_wrong_location() {
    let mut ir = minimal_ir();
    ir["directiveDefinitions"] = json!([
        {
            "name": "cliCommand",
            "locations": ["OBJECT"],
            "repeatable": false
        }
    ]);
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::InvalidDirectiveDefinition { ref directive, .. } if directive == "cliCommand"),
        "got: {err}"
    );
}

#[test]
fn rejects_unknown_directive_on_command_field() {
    let mut ir = minimal_ir();
    ir["types"][0]["fields"] = json!([
        {
            "name": "x",
            "type": { "base": "String", "nullable": true, "isList": false },
            "directives": {
                "flag": { "name": "--x" },
                "custom": {}
            }
        }
    ]);
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::UnknownDirective { ref directive, .. } if directive == "custom"),
        "got: {err}"
    );
}

#[test]
fn rejects_field_with_both_pos_and_flag() {
    let mut ir = minimal_ir();
    ir["types"][0]["fields"] = json!([
        {
            "name": "x",
            "type": { "base": "String", "nullable": true, "isList": false },
            "directives": {
                "pos": { "index": 0 },
                "flag": { "name": "--x" }
            }
        }
    ]);
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::ConflictingBindings { .. }),
        "got: {err}"
    );
}

#[test]
fn rejects_field_with_neither_pos_nor_flag() {
    let mut ir = minimal_ir();
    ir["types"][0]["fields"] = json!([
        {
            "name": "x",
            "type": { "base": "String", "nullable": true, "isList": false },
            "directives": {}
        }
    ]);
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::MissingBinding { .. }),
        "got: {err}"
    );
}

#[test]
fn rejects_unsupported_scalars_in_args_and_results() {
    for scalar in ["Float", "ID", "DateTime"] {
        let mut ir = minimal_ir();
        ir["types"][0]["fields"] = json!([
            {
                "name": "val",
                "type": { "base": scalar, "nullable": true, "isList": false },
                "directives": { "flag": { "name": "--val" } }
            }
        ]);
        let err = lower_ir(&parse_ir(ir)).unwrap_err();
        assert!(
            matches!(err, LoweringError::UnsupportedType { ref type_name, .. } if type_name == scalar),
            "scalar {scalar} got: {err}"
        );
    }

    let mut ir = minimal_ir();
    ir["types"][0]["directives"]["cliCommand"]["emits"] = json!(["Out"]);
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "Out",
        "kind": "OBJECT",
        "directives": { "cliResult": { "id": "demo.out", "version": "1.0.0" } },
        "fields": [
            {
                "name": "score",
                "type": { "base": "Float", "nullable": false, "isList": false },
                "directives": {}
            }
        ]
    }));
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::UnsupportedType { ref type_name, .. } if type_name == "Float"),
        "got: {err}"
    );
}

#[test]
fn rejects_nullable_list_items_and_boolean_lists() {
    let mut ir = minimal_ir();
    ir["types"][0]["fields"] = json!([
        {
            "name": "items",
            "type": { "base": "String", "nullable": true, "isList": true, "listItemNullable": true },
            "directives": { "flag": { "name": "--item" } }
        }
    ]);
    let err = lower_ir(&parse_ir(ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::UnsupportedType { .. }),
        "got: {err}"
    );

    let mut bool_list_ir = minimal_ir();
    bool_list_ir["types"][0]["fields"] = json!([
        {
            "name": "flags",
            "type": { "base": "Boolean", "nullable": false, "isList": true, "listItemNullable": false },
            "directives": { "flag": { "name": "--flag" } }
        }
    ]);
    let err = lower_ir(&parse_ir(bool_list_ir)).unwrap_err();
    assert!(
        matches!(err, LoweringError::UnsupportedType { .. }),
        "got: {err}"
    );
}

#[test]
fn rejects_explicit_null_default_and_invalid_defaults() {
    let mut null_default = minimal_ir();
    null_default["types"][0]["fields"] = json!([
        {
            "name": "opt",
            "type": { "base": "String", "nullable": true, "isList": false },
            "defaultValue": null,
            "directives": { "flag": { "name": "--opt" } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(null_default)),
        Err(LoweringError::InvalidDefault { .. })
    ));

    let mut opt_default = minimal_ir();
    opt_default["types"][0]["fields"] = json!([
        {
            "name": "opt",
            "type": { "base": "String", "nullable": true, "isList": false },
            "defaultValue": "abc",
            "directives": { "flag": { "name": "--opt" } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(opt_default)),
        Err(LoweringError::InvalidDefault { .. })
    ));

    let mut bool_true = minimal_ir();
    bool_true["types"][0]["fields"] = json!([
        {
            "name": "yes",
            "type": { "base": "Boolean", "nullable": false, "isList": false },
            "defaultValue": true,
            "directives": { "flag": { "name": "--yes" } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(bool_true)),
        Err(LoweringError::InvalidDefault { .. })
    ));

    let mut bool_no_default = minimal_ir();
    bool_no_default["types"][0]["fields"] = json!([
        {
            "name": "yes",
            "type": { "base": "Boolean", "nullable": false, "isList": false },
            "directives": { "flag": { "name": "--yes" } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(bool_no_default)),
        Err(LoweringError::InvalidDefault { .. })
    ));

    let mut pos_default = minimal_ir();
    pos_default["types"][0]["fields"] = json!([
        {
            "name": "target",
            "type": { "base": "String", "nullable": false, "isList": false },
            "defaultValue": "main",
            "directives": { "pos": { "index": 0 } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(pos_default)),
        Err(LoweringError::InvalidDefault { .. })
    ));

    let mut bad_enum_default = minimal_ir();
    bad_enum_default["types"][0]["fields"] = json!([
        {
            "name": "mode",
            "type": { "base": "Mode", "nullable": false, "isList": false },
            "defaultValue": "BOGUS",
            "directives": { "flag": { "name": "--mode" } }
        }
    ]);
    bad_enum_default["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "name": "Mode",
            "kind": "ENUM",
            "directives": {},
            "enumValues": ["FAST", "FULL"]
        }));
    assert!(matches!(
        lower_ir(&parse_ir(bad_enum_default)),
        Err(LoweringError::InvalidDefault { .. })
    ));
}

#[test]
fn accepts_valid_scalar_and_enum_defaults() {
    let mut ir = minimal_ir();
    ir["types"][0]["fields"] = json!([
        {
            "name": "count",
            "type": { "base": "Int", "nullable": false, "isList": false },
            "defaultValue": 42,
            "directives": { "flag": { "name": "--count" } }
        },
        {
            "name": "label",
            "type": { "base": "String", "nullable": false, "isList": false },
            "defaultValue": "ok",
            "directives": { "flag": { "name": "--label" } }
        },
        {
            "name": "mode",
            "type": { "base": "Mode", "nullable": false, "isList": false },
            "defaultValue": "FULL",
            "directives": { "flag": { "name": "--mode" } }
        },
        {
            "name": "verbose",
            "type": { "base": "Boolean", "nullable": true, "isList": false },
            "directives": { "flag": { "name": "--verbose", "short": "-v" } }
        }
    ]);
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "Mode",
        "kind": "ENUM",
        "directives": {},
        "enumValues": ["FAST", "FULL"]
    }));

    let canon = lower_ir(&parse_ir(ir)).expect("valid defaults must lower");
    let flags = &canon.commands[0].flags;
    assert_eq!(flags[0].long, "--count");
    assert_eq!(flags[0].default, Some(FlagDefault::Int(42)));
    assert_eq!(flags[1].long, "--label");
    assert_eq!(flags[1].default, Some(FlagDefault::String("ok".to_owned())));
    assert_eq!(flags[2].long, "--mode");
    assert_eq!(
        flags[2].default,
        Some(FlagDefault::String("FULL".to_owned()))
    );
    assert_eq!(flags[3].long, "--verbose");
    assert_eq!(flags[3].default, None);
}

#[test]
fn rejects_colliding_command_paths_and_flags() {
    let prefix_ir = json!({
        "version": "1.0.0",
        "schemaDirectives": {
            "cliTool": { "name": "demo", "version": "1.0.0", "intent": "Demo" }
        },
        "types": [
            {
                "name": "SpaceArgs",
                "kind": "INPUT_OBJECT",
                "directives": {
                    "cliCommand": { "name": "space", "intent": "Space", "idempotent": true, "network": false }
                },
                "fields": []
            },
            {
                "name": "VerifyArgs",
                "kind": "INPUT_OBJECT",
                "directives": {
                    "cliCommand": { "name": "space.verify", "intent": "Verify", "idempotent": true, "network": false }
                },
                "fields": []
            }
        ]
    });
    assert!(matches!(
        lower_ir(&parse_ir(prefix_ir)),
        Err(LoweringError::Canon(CanonError::InvalidContract { .. }))
    ));

    let mut dup_short = minimal_ir();
    dup_short["types"][0]["fields"] = json!([
        {
            "name": "quiet",
            "type": { "base": "Boolean", "nullable": true, "isList": false },
            "directives": { "flag": { "name": "--quiet", "short": "-q" } }
        },
        {
            "name": "query",
            "type": { "base": "String", "nullable": true, "isList": false },
            "directives": { "flag": { "name": "--query", "short": "-q" } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(dup_short)),
        Err(LoweringError::Canon(CanonError::InvalidContract { .. }))
    ));

    let mut reserved = minimal_ir();
    reserved["types"][0]["fields"] = json!([
        {
            "name": "help",
            "type": { "base": "Boolean", "nullable": true, "isList": false },
            "directives": { "flag": { "name": "--help" } }
        }
    ]);
    assert!(matches!(
        lower_ir(&parse_ir(reserved)),
        Err(LoweringError::Canon(CanonError::InvalidContract { .. }))
    ));
}

#[test]
fn rejects_missing_required_cli_command_booleans() {
    let ir = json!({
        "version": "1.0.0",
        "schemaDirectives": {
            "cliTool": { "name": "demo", "version": "1.0.0", "intent": "Demo" }
        },
        "types": [
            {
                "name": "RunArgs",
                "kind": "INPUT_OBJECT",
                "directives": {
                    "cliCommand": { "name": "run", "intent": "Run" }
                },
                "fields": []
            }
        ]
    });
    assert!(matches!(
        lower_ir(&parse_ir(ir)),
        Err(LoweringError::InvalidDirectiveArgument { ref directive, .. }) if directive == "cliCommand"
    ));
}

#[test]
fn rejects_unresolved_emits_and_unreferenced_results() {
    let mut missing_emit = minimal_ir();
    missing_emit["types"][0]["directives"]["cliCommand"]["emits"] = json!(["DoesNotExist"]);
    assert!(matches!(
        lower_ir(&parse_ir(missing_emit)),
        Err(LoweringError::UnresolvedResultType { ref target, .. }) if target == "DoesNotExist"
    ));

    let mut unref_result = minimal_ir();
    unref_result["types"].as_array_mut().unwrap().push(json!({
        "name": "OrphanResult",
        "kind": "OBJECT",
        "directives": { "cliResult": { "id": "demo.orphan", "version": "1.0.0" } },
        "fields": [
            {
                "name": "ok",
                "type": { "base": "Boolean", "nullable": false, "isList": false },
                "directives": {}
            }
        ]
    }));
    assert!(matches!(
        lower_ir(&parse_ir(unref_result)),
        Err(LoweringError::Canon(CanonError::InvalidContract { .. }))
    ));
}

#[test]
fn lowers_command_emitting_parley_vous_message_and_mixed_cli_result() {
    let mut ir = minimal_ir();
    ir["types"][0]["directives"]["cliCommand"]["emits"] = json!(["CliSummary", "RepoObserved"]);
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "Int64",
        "kind": "SCALAR",
        "directives": { "parley_vous_int64": {} },
        "fields": []
    }));
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "SchemaRef",
        "kind": "OBJECT",
        "directives": { "parley_vous_closed": {} },
        "fields": [
            { "name": "id", "type": { "base": "String", "nullable": false, "isList": false }, "directives": {} },
            { "name": "version", "type": { "base": "String", "nullable": false, "isList": false }, "directives": {} }
        ]
    }));
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "CliSummary",
        "kind": "OBJECT",
        "directives": { "cliResult": { "id": "demo.summary", "version": "1.0.0" } },
        "fields": [
            { "name": "ok", "type": { "base": "Boolean", "nullable": false, "isList": false }, "directives": {} }
        ]
    }));
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "RepoObserved",
        "kind": "OBJECT",
        "directives": {
            "parley_vous_message": { "id": "demo.repo", "version": "1.2.0", "title": "repo" },
            "parley_vous_closed": {}
        },
        "fields": [
            {
                "name": "event",
                "type": { "base": "String", "nullable": false, "isList": false },
                "directives": { "parley_vous_const": { "string": "result" } }
            },
            {
                "name": "t",
                "type": { "base": "Int64", "nullable": false, "isList": false },
                "directives": { "parley_vous_minimum": { "value": 0 } }
            },
            {
                "name": "_schema",
                "type": { "base": "SchemaRef", "nullable": false, "isList": false },
                "directives": { "parley_vous_message_ref": {} }
            }
        ]
    }));

    let canon = lower_ir(&parse_ir(ir))
        .expect("lowering both @cliResult and @parley_vous_message should succeed");
    assert_eq!(canon.commands[0].emits.len(), 2);
    assert_eq!(canon.commands[0].emits[0].id, "demo.repo");
    assert_eq!(canon.commands[0].emits[0].version, "1.2.0");
    assert_eq!(canon.commands[0].emits[1].id, "demo.summary");
    assert_eq!(canon.commands[0].emits[1].version, "1.0.0");
    assert!(
        canon
            .results
            .iter()
            .any(|r| r.id == "demo.repo" && r.version == "1.2.0" && r.root_type == "RepoObserved")
    );
}

#[test]
fn rejects_type_carrying_both_cli_result_and_parley_vous_message() {
    let mut ir = minimal_ir();
    ir["types"][0]["directives"]["cliCommand"]["emits"] = json!(["DualOut"]);
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "DualOut",
        "kind": "OBJECT",
        "directives": {
            "cliResult": { "id": "demo.dual", "version": "1.0.0" },
            "parley_vous_message": { "id": "demo.dual", "version": "1.0.0" }
        },
        "fields": [
            { "name": "ok", "type": { "base": "Boolean", "nullable": false, "isList": false }, "directives": {} }
        ]
    }));

    assert!(matches!(
        lower_ir(&parse_ir(ir)),
        Err(LoweringError::InvalidDirectiveTarget { .. })
    ));
}

#[test]
fn lowers_parley_vous_scalar_field_in_message_result() {
    let mut ir = minimal_ir();
    ir["types"][0]["directives"]["cliCommand"]["emits"] = json!(["ClaimOut"]);
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "JSON",
        "kind": "SCALAR",
        "directives": { "parley_vous_scalar": { "json": "any" } },
        "fields": []
    }));
    ir["types"].as_array_mut().unwrap().push(json!({
        "name": "ClaimOut",
        "kind": "OBJECT",
        "directives": {
            "parley_vous_message": { "id": "demo.claim", "version": "1.0.0", "title": "claim" },
            "parley_vous_closed": {}
        },
        "fields": [
            {
                "name": "value",
                "type": { "base": "JSON", "nullable": false, "isList": false },
                "directives": {}
            }
        ]
    }));

    let canon = lower_ir(&parse_ir(ir)).expect("lowering @parley_vous_scalar field should succeed");
    assert_eq!(canon.commands[0].emits.len(), 1);
    assert_eq!(canon.commands[0].emits[0].id, "demo.claim");
}
