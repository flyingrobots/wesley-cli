//! Integration tests for `wesley_cli_rust::emit_schemas_module` (RFC 0001 §6.1).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, process::Command};
use tempfile::tempdir;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_rust::emit_schemas_module;
use wesley_cli_schema::{DRAFT_2020_12_SCHEMA, emit_schemas};

const QW_CANON_JSON: &str = include_str!("../../../corpus/cli-v1/canon/positive/qw.canon.json");
const QW_REORDERED_CANON_JSON: &str =
    include_str!("../../../corpus/cli-v1/canon/positive/qw-reordered.canon.json");
const NUMERIC_AND_LIST_CANON_JSON: &str =
    include_str!("../../../corpus/cli-v1/canon/positive/numeric-and-list.canon.json");
const QW_PAYLOADS_JSON: &str = include_str!("../../../corpus/cli-v1/payloads/qw-payloads.json");

const ENVELOPE_KEYS: &[&str] = &["_schema", "seq", "t", "run"];

#[derive(Debug)]
struct ExtractedResult {
    id: String,
    version: String,
    root_type: String,
    schema: Value,
}

#[derive(Debug)]
struct ExtractedSchemas {
    invocation: Value,
    commands: BTreeMap<String, Value>,
    command_order: Vec<String>,
    results: Vec<ExtractedResult>,
}

/// Compile `generated_source` standalone (`--crate-type=lib --edition=2024 -Dwarnings`),
/// then compile and run a `std`-only witness binary that extracts all schemas via the
/// emitted constants and lookup helpers.
fn compile_and_extract_schemas(generated_source: &str) -> ExtractedSchemas {
    let dir = tempdir().unwrap();
    let gen_path = dir.path().join("generated.rs");
    let main_path = dir.path().join("main.rs");
    let lib_path = dir.path().join("libgenerated.rlib");
    let exe_path = dir.path().join("witness");

    let witness_main = r#"
pub mod generated;

fn main() {
    // Exercise standalone constants and lookup helpers.
    assert!(generated::command_arg_schema("__nonexistent__").is_none());
    assert!(generated::result_schema("__nonexistent__", "0.0.0").is_none());

    println!("INVOCATION\t{}", generated::INVOCATION_SCHEMA_JSON);

    for &(cmd_id, schema_json) in generated::COMMAND_ARG_SCHEMAS {
        let looked_up = generated::command_arg_schema(cmd_id);
        assert_eq!(
            looked_up,
            ::std::option::Option::Some(schema_json),
            "command_arg_schema lookup mismatch for {cmd_id}"
        );
        println!("COMMAND\t{cmd_id}\t{schema_json}");
    }

    for entry in generated::RESULT_SCHEMAS {
        let looked_up = generated::result_schema(entry.id, entry.version);
        assert_eq!(
            looked_up,
            ::std::option::Option::Some(entry),
            "result_schema lookup mismatch for {}@{}",
            entry.id,
            entry.version
        );
        assert!(generated::result_schema(entry.id, "999.999.999").is_none());
        println!(
            "RESULT\t{}\t{}\t{}\t{}",
            entry.id, entry.version, entry.root_type, entry.schema_json
        );
    }
}
"#;

    fs::write(&gen_path, generated_source).unwrap();
    fs::write(&main_path, witness_main).unwrap();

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

    let stdout = String::from_utf8(run_out.stdout).unwrap();
    let mut invocation: Option<Value> = None;
    let mut commands = BTreeMap::new();
    let mut command_order = Vec::new();
    let mut results = Vec::new();

    for line in stdout.lines() {
        let mut parts = line.splitn(2, '\t');
        let tag = parts.next().expect("line tag");
        let rest = parts.next().expect("line payload");
        match tag {
            "INVOCATION" => {
                invocation = Some(serde_json::from_str(rest).expect("valid invocation JSON"));
            }
            "COMMAND" => {
                let mut cmd_parts = rest.splitn(2, '\t');
                let cmd_id = cmd_parts.next().expect("command id").to_owned();
                let schema: Value =
                    serde_json::from_str(cmd_parts.next().expect("command schema JSON"))
                        .expect("valid command schema JSON");
                command_order.push(cmd_id.clone());
                commands.insert(cmd_id, schema);
            }
            "RESULT" => {
                let mut res_parts = rest.splitn(4, '\t');
                let id = res_parts.next().expect("result id").to_owned();
                let version = res_parts.next().expect("result version").to_owned();
                let root_type = res_parts.next().expect("result root_type").to_owned();
                let schema: Value =
                    serde_json::from_str(res_parts.next().expect("result schema JSON"))
                        .expect("valid result schema JSON");
                results.push(ExtractedResult {
                    id,
                    version,
                    root_type,
                    schema,
                });
            }
            other => panic!("unexpected witness output tag: {other}"),
        }
    }

    ExtractedSchemas {
        invocation: invocation.expect("INVOCATION line must be present"),
        commands,
        command_order,
        results,
    }
}

fn assert_valid_draft_2020_12(schema: &Value, label: &str) {
    assert_eq!(
        schema.get("$schema").and_then(Value::as_str),
        Some(DRAFT_2020_12_SCHEMA),
        "{label}: schema must declare Draft 2020-12 $schema URI"
    );
    assert!(
        jsonschema::draft202012::meta::is_valid(schema),
        "{label}: schema must be valid Draft 2020-12: {schema}"
    );
}

fn assert_matches_shared_emitter(canon: &CanonV1, label: &str) -> ExtractedSchemas {
    // Oracle: wesley_cli_schema::emit_schemas(&canon) (RFC 0001 §6.1).
    let expected = emit_schemas(canon).unwrap();
    let generated_source = emit_schemas_module(canon).unwrap();
    let extracted = compile_and_extract_schemas(&generated_source);

    assert_valid_draft_2020_12(&extracted.invocation, &format!("{label} invocation"));
    assert_eq!(
        extracted.invocation, expected.invocation,
        "{label}: invocation schema must match wesley_cli_schema::emit_schemas exactly"
    );

    let expected_command_ids: Vec<String> = expected.commands.keys().cloned().collect();
    assert_eq!(
        extracted.command_order, expected_command_ids,
        "{label}: COMMAND_ARG_SCHEMAS must be in canonical sorted command_id order"
    );
    for (cmd_id, expected_schema) in &expected.commands {
        let actual = extracted
            .commands
            .get(cmd_id)
            .unwrap_or_else(|| panic!("{label}: missing command schema for {cmd_id}"));
        assert_valid_draft_2020_12(actual, &format!("{label} command {cmd_id}"));
        assert_eq!(
            actual, expected_schema,
            "{label}: command schema for {cmd_id} must match wesley_cli_schema::emit_schemas"
        );
    }

    assert_eq!(
        extracted.results.len(),
        expected.results.len(),
        "{label}: result schema count mismatch"
    );
    for (actual, exp) in extracted.results.iter().zip(&expected.results) {
        assert_eq!(actual.id, exp.id, "{label}: result id mismatch");
        assert_eq!(
            actual.version, exp.version,
            "{label}: result version mismatch"
        );
        assert_eq!(
            actual.root_type, exp.root_type,
            "{label}: result root_type mismatch"
        );
        assert_valid_draft_2020_12(
            &actual.schema,
            &format!("{label} result {}@{}", actual.id, actual.version),
        );
        assert_eq!(
            actual.schema, exp.schema,
            "{label}: result schema for {}@{} must match wesley_cli_schema::emit_schemas",
            exp.id, exp.version
        );
    }

    extracted
}

fn collect_object_property_keys(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(props)) = map.get("properties") {
                for key in props.keys() {
                    keys.push(key.clone());
                }
            }
            if let Some(Value::Array(req)) = map.get("required") {
                for item in req {
                    if let Some(name) = item.as_str() {
                        keys.push(name.to_owned());
                    }
                }
            }
            for child in map.values() {
                collect_object_property_keys(child, keys);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_object_property_keys(item, keys);
            }
        }
        _ => {}
    }
}

#[test]
fn qw_canon_emitted_schemas_match_shared_emitter_exactly() {
    let canon = decode_strict_json(QW_CANON_JSON).unwrap();
    let extracted = assert_matches_shared_emitter(&canon, "qw.canon.json");
    assert_eq!(extracted.commands.len(), 2);
    assert_eq!(extracted.results.len(), 1);
}

#[test]
fn numeric_and_list_emitted_schemas_match_shared_emitter_exactly() {
    let canon = decode_strict_json(NUMERIC_AND_LIST_CANON_JSON).unwrap();
    let extracted = assert_matches_shared_emitter(&canon, "numeric-and-list.canon.json");
    assert_eq!(extracted.commands.len(), 1);
    assert!(extracted.results.is_empty());
}

#[test]
fn qw_payload_vectors_validate_against_schemas_extracted_from_compiled_rust() {
    // Oracle: corpus/cli-v1/payloads/qw-payloads.json (13 conformance cases).
    let canon = decode_strict_json(QW_CANON_JSON).unwrap();
    let generated_source = emit_schemas_module(&canon).unwrap();
    let extracted = compile_and_extract_schemas(&generated_source);

    let doc: Value = serde_json::from_str(QW_PAYLOADS_JSON).unwrap();
    let cases = doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("qw-payloads.json must contain a cases array");
    assert_eq!(
        cases.len(),
        13,
        "expected exactly 13 cases in qw-payloads.json"
    );

    let mut schema_checked = 0usize;
    let mut canon_checked = 0usize;

    for case in cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        let target = case
            .get("target")
            .and_then(Value::as_str)
            .expect("case target");
        let expected_valid = case
            .get("valid")
            .and_then(Value::as_bool)
            .expect("case valid");
        let payload = case.get("payload").expect("case payload");

        if target == "canon" {
            let payload_str = serde_json::to_string(payload).unwrap();
            let actual_valid = decode_strict_json(&payload_str).is_ok();
            assert_eq!(
                actual_valid, expected_valid,
                "case `{id}` (target `{target}`): expected valid={expected_valid}, got {actual_valid}"
            );
            canon_checked += 1;
        } else if target == "invocation" {
            let validator = jsonschema::draft202012::new(&extracted.invocation)
                .expect("invocation schema must compile under Draft 2020-12");
            let actual_valid = validator.is_valid(payload);
            assert_eq!(
                actual_valid, expected_valid,
                "case `{id}` (target `{target}`): expected valid={expected_valid}, got {actual_valid}"
            );
            schema_checked += 1;
        } else if let Some(cmd_id) = target.strip_prefix("args:") {
            let schema = extracted.commands.get(cmd_id).unwrap_or_else(|| {
                panic!("case `{id}`: missing command arg schema for `{cmd_id}`")
            });
            let validator = jsonschema::draft202012::new(schema)
                .unwrap_or_else(|err| panic!("case `{id}`: invalid schema for `{cmd_id}`: {err}"));
            let actual_valid = validator.is_valid(payload);
            assert_eq!(
                actual_valid, expected_valid,
                "case `{id}` (target `{target}`): expected valid={expected_valid}, got {actual_valid}"
            );
            schema_checked += 1;
        } else if let Some(res_ref) = target.strip_prefix("result:") {
            let (res_id, res_version) = res_ref
                .split_once('@')
                .unwrap_or_else(|| panic!("case `{id}`: malformed result target `{target}`"));
            let entry = extracted
                .results
                .iter()
                .find(|entry| entry.id == res_id && entry.version == res_version)
                .unwrap_or_else(|| {
                    panic!("case `{id}`: missing result schema for `{res_id}@{res_version}`")
                });
            let validator = jsonschema::draft202012::new(&entry.schema).unwrap_or_else(|err| {
                panic!("case `{id}`: invalid result schema for `{res_id}@{res_version}`: {err}")
            });
            let actual_valid = validator.is_valid(payload);
            assert_eq!(
                actual_valid, expected_valid,
                "case `{id}` (target `{target}`): expected valid={expected_valid}, got {actual_valid}"
            );
            schema_checked += 1;
        } else {
            panic!("case `{id}`: unrecognized target `{target}`");
        }
    }

    assert_eq!(canon_checked, 3, "expected 3 canon payload cases");
    assert_eq!(schema_checked, 10, "expected 10 schema-validated cases");
}

#[test]
fn emitted_result_payload_schemas_exclude_parley_vous_envelope_fields() {
    // Oracle: RFC 0001 §6.1 strict separation between payload schemas and Parley-vous wire envelopes.
    let canon = decode_strict_json(QW_CANON_JSON).unwrap();
    let generated_source = emit_schemas_module(&canon).unwrap();
    let extracted = compile_and_extract_schemas(&generated_source);

    assert!(
        !extracted.results.is_empty(),
        "expected at least one result schema witness"
    );

    let mut inspected_keys = 0usize;
    for entry in &extracted.results {
        let mut keys = Vec::new();
        collect_object_property_keys(&entry.schema, &mut keys);
        assert!(
            !keys.is_empty(),
            "result schema {}@{} must expose payload property keys",
            entry.id,
            entry.version
        );
        inspected_keys += keys.len();
        for forbidden in ENVELOPE_KEYS {
            assert!(
                !keys.iter().any(|k| k == forbidden),
                "result schema {}@{} must not inject Parley-vous envelope field `{forbidden}`: {}",
                entry.id,
                entry.version,
                entry.schema
            );
        }
    }
    assert!(
        inspected_keys > 0,
        "must have inspected at least one result property key"
    );
}

#[test]
fn emission_is_deterministic_across_reordered_canon() {
    let a = decode_strict_json(QW_CANON_JSON).unwrap();
    let b = decode_strict_json(QW_REORDERED_CANON_JSON).unwrap();

    let out_a = emit_schemas_module(&a).unwrap();
    let out_b = emit_schemas_module(&b).unwrap();

    assert_eq!(out_a, out_b);
    assert!(
        out_a.contains("qw.install.result"),
        "expected qw.install.result in deterministic schema module:\n{out_a}"
    );
    assert!(
        out_a.contains("warpspace.verify"),
        "expected warpspace.verify in deterministic schema module:\n{out_a}"
    );
}

#[test]
fn special_characters_and_nested_defs_compile_and_match_shared_emitter() {
    let stress = "Quotes \"here\", backslash \\ and raw \"# delimiter\nnewline — Ω";
    let raw = json!({
        "format": "wesley.cli.canon/v1",
        "profile": "cli/v1",
        "tool": {
            "name": "escape-check",
            "version": "1.0.0",
            "intent": stress
        },
        "commands": [
            {
                "id": "run",
                "path": ["run"],
                "argsType": "RunArgs",
                "intent": "Exercise escaping, nested $defs, exclusive groups, optional booleans, and i32 bounds",
                "description": stress,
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
                        "long": "--verbose",
                        "name": "verbose",
                        "type": { "kind": "SCALAR", "name": "Boolean", "list": false, "required": false }
                    }
                ],
                "exclusiveGroups": [
                    {
                        "group": "mode",
                        "members": ["alpha", "beta"]
                    }
                ],
                "emits": [
                    { "id": "escape.run.result", "version": "1.0.0" }
                ]
            }
        ],
        "results": [
            {
                "id": "escape.run.result",
                "version": "1.0.0",
                "rootType": "RunResult"
            }
        ],
        "types": [
            {
                "kind": "OBJECT",
                "name": "ChildNode",
                "fields": [
                    {
                        "name": "note",
                        "description": stress,
                        "type": { "kind": "SCALAR", "name": "String", "nullable": true }
                    }
                ]
            },
            {
                "kind": "OBJECT",
                "name": "RunResult",
                "fields": [
                    {
                        "name": "child",
                        "type": { "kind": "OBJECT", "name": "ChildNode", "nullable": true }
                    },
                    {
                        "name": "value",
                        "type": { "kind": "SCALAR", "name": "Int", "nullable": false }
                    }
                ]
            }
        ]
    });

    let canon = decode_strict_json(&raw.to_string()).unwrap();
    let extracted = assert_matches_shared_emitter(&canon, "special-chars-and-nested-defs");
    assert_eq!(extracted.results.len(), 1);
    assert!(
        extracted.results[0].schema.get("$defs").is_some(),
        "expected nested $defs in RunResult schema: {}",
        extracted.results[0].schema
    );
    assert_eq!(
        extracted.commands["run"]
            .get("description")
            .and_then(Value::as_str),
        Some(stress),
        "expected special-character stress string in extracted command schema"
    );
    assert_eq!(
        extracted.results[0]
            .schema
            .pointer("/$defs/ChildNode/properties/note/description")
            .and_then(Value::as_str),
        Some(stress),
        "expected special-character stress string in extracted result schema"
    );
}

#[test]
fn invalid_canon_is_rejected_by_emit_schemas_module() {
    let mut canon = decode_strict_json(QW_CANON_JSON).unwrap();
    canon.commands.clear();
    let err = emit_schemas_module(&canon).expect_err("empty commands must fail closed");
    assert!(
        matches!(err, wesley_cli_rust::Error::SchemaEmission(_)),
        "expected SchemaEmission error for invalid canon, got: {err:?}"
    );
}
