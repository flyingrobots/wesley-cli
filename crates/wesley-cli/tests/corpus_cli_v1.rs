//! Conformance corpus integrity and validation tests for `corpus/cli-v1/`
//! (RFC 0001 §4, §5, §8.1 and `flyingrobots/wesley-cli#2`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use wesley_cli_canon::{
    CanonError, canonicalize_jcs, decode_strict_json, fingerprint_v1, validate_canon,
};

const EXPECTED_FORMAT: &str = "wesley.cli.canon/v1";
const EXPECTED_PROFILE: &str = "cli/v1";

const VALID_DIAGNOSTIC_CODES: &[&str] = &[
    "cli.invalid_token",
    "cli.missing_command",
    "cli.unknown_command",
    "cli.unexpected_control",
    "cli.unknown_option",
    "cli.duplicate_option",
    "cli.missing_value",
    "cli.unexpected_value",
    "cli.invalid_type",
    "cli.unexpected_positional",
    "cli.mutually_exclusive",
    "cli.missing_required",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CorpusManifest {
    corpus_version: String,
    format: String,
    profile: String,
    canon_schema: String,
    canon_positive: Vec<CanonPositiveEntry>,
    canon_negative: Vec<CanonNegativeEntry>,
    argv_vectors: Vec<String>,
    usage_facts: Vec<String>,
    payload_vectors: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanonPositiveEntry {
    id: String,
    path: String,
    expected_sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanonNegativeEntry {
    id: String,
    path: String,
    expected_error_category: String,
    #[serde(default)]
    expect_schema_invalid: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ArgvVectorFile {
    contract: String,
    contract_sha256: String,
    cases: Vec<ArgvCase>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ArgvCase {
    id: String,
    argv: Vec<String>,
    #[serde(default)]
    argv_hex_tokens: Option<Vec<String>>,
    outcome: ArgvOutcome,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum ArgvOutcome {
    #[serde(rename_all = "camelCase")]
    Invocation {
        command: String,
        args: BTreeMap<String, Value>,
    },
    #[serde(rename_all = "camelCase")]
    Control {
        action: String,
        #[serde(default)]
        node: Option<String>,
        #[serde(default)]
        version: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Diagnostic {
        code: String,
        #[serde(default)]
        token_index: Option<usize>,
        #[serde(default)]
        first_token_index: Option<usize>,
        #[serde(default)]
        command: Option<String>,
        #[serde(default)]
        command_prefix: Option<String>,
        #[serde(default)]
        field: Option<String>,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        fields: Option<Vec<String>>,
        #[serde(default)]
        expected_type: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UsageFactsFile {
    contract: String,
    contract_sha256: String,
    nodes: Vec<UsageNodeFacts>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UsageNodeFacts {
    id: String,
    kind: String,
    path: Vec<String>,
    intent: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    subcommands: Vec<String>,
    #[serde(default)]
    positionals: Vec<UsagePositionalFact>,
    #[serde(default)]
    flags: Vec<UsageFlagFact>,
    #[serde(default)]
    exclusive_groups: Vec<UsageExclusiveGroupFact>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UsagePositionalFact {
    name: String,
    index: u32,
    rest: bool,
    required: bool,
    #[serde(rename = "type")]
    type_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UsageFlagFact {
    long: String,
    #[serde(default)]
    short: Option<String>,
    name: String,
    required: bool,
    list: bool,
    #[serde(rename = "type")]
    type_name: String,
    #[serde(default)]
    default: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UsageExclusiveGroupFact {
    group: String,
    members: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PayloadVectorFile {
    contract: String,
    contract_sha256: String,
    cases: Vec<PayloadCase>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PayloadCase {
    id: String,
    target: String,
    valid: bool,
    payload: Value,
    #[serde(default)]
    expected_error_category: Option<String>,
}

fn corpus_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root must exist")
        .join("corpus")
        .join("cli-v1")
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
}

fn load_manifest() -> (PathBuf, CorpusManifest) {
    let root = corpus_root();
    let manifest_path = root.join("manifest.json");
    let raw = read_text(&manifest_path);
    let manifest: CorpusManifest = serde_json::from_str(&raw)
        .unwrap_or_else(|err| panic!("invalid corpus manifest {}: {err}", manifest_path.display()));
    assert_eq!(manifest.format, EXPECTED_FORMAT);
    assert_eq!(manifest.profile, EXPECTED_PROFILE);
    assert!(!manifest.corpus_version.is_empty());
    (root, manifest)
}

fn error_category(err: &CanonError) -> &'static str {
    match err {
        CanonError::InputLimit { .. } => "InputLimit",
        CanonError::InvalidJson { .. } => "InvalidJson",
        CanonError::DuplicateJsonKey { .. } => "DuplicateJsonKey",
        CanonError::InvalidNumber { .. } => "InvalidNumber",
        CanonError::InvalidString { .. } => "InvalidString",
        CanonError::UnknownField { .. } => "UnknownField",
        CanonError::UnsupportedFormat { .. } => "UnsupportedFormat",
        CanonError::UnsupportedProfile { .. } => "UnsupportedProfile",
        CanonError::InvalidContract { .. } => "InvalidContract",
        CanonError::UnresolvedReference { .. } => "UnresolvedReference",
        CanonError::NotImplemented { .. } => "NotImplemented",
        _ => "Other",
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

#[test]
fn positive_canon_vectors_decode_validate_and_match_fingerprint_and_schema() {
    let (root, manifest) = load_manifest();
    assert!(
        !manifest.canon_positive.is_empty(),
        "corpus must include positive canon vectors"
    );

    let schema_raw = read_text(&root.join(&manifest.canon_schema));
    let schema_json: Value = serde_json::from_str(&schema_raw).expect("valid schema JSON");
    let validator = jsonschema::validator_for(&schema_json).expect("schema must compile");

    let mut seen_ids = BTreeSet::new();
    for entry in &manifest.canon_positive {
        assert!(
            seen_ids.insert(entry.id.clone()),
            "duplicate positive canon id: {}",
            entry.id
        );
        let raw = read_text(&root.join(&entry.path));
        let value: Value = serde_json::from_str(&raw)
            .unwrap_or_else(|err| panic!("positive vector {} invalid JSON: {err}", entry.id));
        assert!(
            validator.is_valid(&value),
            "positive vector {} failed schema validation: {:?}",
            entry.id,
            validator
                .iter_errors(&value)
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
        );

        let decoded = decode_strict_json(&raw)
            .unwrap_or_else(|err| panic!("positive vector {} failed decode: {err}", entry.id));
        let validated = validate_canon(&decoded)
            .unwrap_or_else(|err| panic!("positive vector {} failed validate: {err}", entry.id));

        let canonical_bytes = canonicalize_jcs(&validated)
            .unwrap_or_else(|err| panic!("positive vector {} failed JCS: {err}", entry.id));
        assert!(!canonical_bytes.starts_with(b"\xEF\xBB\xBF"));
        assert!(!canonical_bytes.ends_with(b"\n"));

        let digest = fingerprint_v1(&validated)
            .unwrap_or_else(|err| panic!("positive vector {} failed fingerprint: {err}", entry.id));
        assert_eq!(
            digest, entry.expected_sha256,
            "fingerprint mismatch for positive vector {}",
            entry.id
        );
    }
}

#[test]
fn negative_canon_vectors_fail_closed_with_expected_error_category() {
    let (root, manifest) = load_manifest();
    assert!(
        !manifest.canon_negative.is_empty(),
        "corpus must include negative canon vectors"
    );

    let schema_raw = read_text(&root.join(&manifest.canon_schema));
    let schema_json: Value = serde_json::from_str(&schema_raw).expect("valid schema JSON");
    let validator = jsonschema::validator_for(&schema_json).expect("schema must compile");

    let mut seen_ids = BTreeSet::new();
    for entry in &manifest.canon_negative {
        assert!(
            seen_ids.insert(entry.id.clone()),
            "duplicate negative canon id: {}",
            entry.id
        );
        let raw = read_text(&root.join(&entry.path));

        if entry.expect_schema_invalid
            && let Ok(val) = serde_json::from_str::<Value>(&raw)
        {
            assert!(
                !validator.is_valid(&val),
                "negative vector {} expected to fail JSON Schema validation",
                entry.id
            );
        }

        let err = match decode_strict_json(&raw) {
            Ok(decoded) => match validate_canon(&decoded) {
                Ok(_) => panic!(
                    "negative vector {} unexpectedly succeeded decode and validate",
                    entry.id
                ),
                Err(err) => err,
            },
            Err(err) => err,
        };

        assert_eq!(
            error_category(&err),
            entry.expected_error_category,
            "negative vector {} failed with unexpected error: {err:?}",
            entry.id
        );
    }
}

#[test]
fn argv_vectors_match_rfc_0001_diagnostic_coordinates_and_cover_controls() {
    let (root, manifest) = load_manifest();
    assert!(
        !manifest.argv_vectors.is_empty(),
        "corpus must include argv vectors"
    );

    let mut seen_case_ids = BTreeSet::new();
    let mut seen_diagnostic_codes = BTreeSet::new();
    let mut saw_help_control = false;
    let mut saw_version_control = false;
    let mut saw_hostile_key = false;

    for rel_path in &manifest.argv_vectors {
        let raw = read_text(&root.join(rel_path));
        let file: ArgvVectorFile = serde_json::from_str(&raw)
            .unwrap_or_else(|err| panic!("invalid argv vector file {rel_path}: {err}"));

        let contract_raw = read_text(&root.join(&file.contract));
        let contract = decode_strict_json(&contract_raw).expect("contract must decode");
        let contract_digest = fingerprint_v1(&contract).expect("contract fingerprint");
        assert_eq!(contract_digest, file.contract_sha256);

        for case in &file.cases {
            assert!(
                seen_case_ids.insert(case.id.clone()),
                "duplicate argv case id: {}",
                case.id
            );
            if case
                .argv
                .iter()
                .any(|t| t == "__proto__" || t == "constructor")
            {
                saw_hostile_key = true;
            }
            if let Some(hex_tokens) = &case.argv_hex_tokens {
                assert!(!hex_tokens.is_empty());
                for token_hex in hex_tokens {
                    let bytes = hex::decode(token_hex)
                        .unwrap_or_else(|err| panic!("invalid hex in {}: {err}", case.id));
                    assert!(!bytes.is_empty());
                }
            }

            match &case.outcome {
                ArgvOutcome::Invocation { command, args } => {
                    assert!(
                        contract.commands.iter().any(|c| c.id == *command),
                        "case {} references unknown command {command}",
                        case.id
                    );
                    if args.contains_key("__proto__") || args.contains_key("constructor") {
                        saw_hostile_key = true;
                    }
                }
                ArgvOutcome::Control {
                    action,
                    node,
                    version,
                } => match action.as_str() {
                    "help" => {
                        saw_help_control = true;
                        assert!(node.is_some(), "help control in {} needs node", case.id);
                    }
                    "version" => {
                        saw_version_control = true;
                        assert_eq!(
                            version.as_deref(),
                            Some(contract.tool.version.as_str()),
                            "version mismatch in {}",
                            case.id
                        );
                    }
                    other => panic!("unexpected control action `{other}` in {}", case.id),
                },
                ArgvOutcome::Diagnostic {
                    code,
                    token_index,
                    first_token_index,
                    command,
                    command_prefix,
                    field,
                    group,
                    fields,
                    expected_type,
                } => {
                    assert!(
                        VALID_DIAGNOSTIC_CODES.contains(&code.as_str()),
                        "invalid diagnostic code `{code}` in {}",
                        case.id
                    );
                    seen_diagnostic_codes.insert(code.clone());
                    match code.as_str() {
                        "cli.invalid_token" => assert!(token_index.is_some()),
                        "cli.missing_command" => assert!(command_prefix.is_some()),
                        "cli.unknown_command" => {
                            assert!(command_prefix.is_some());
                            assert!(token_index.is_some());
                        }
                        "cli.unexpected_control" => {
                            assert!(command.is_some() || command_prefix.is_some());
                            assert!(token_index.is_some());
                        }
                        "cli.unknown_option" | "cli.unexpected_positional" => {
                            assert!(command.is_some());
                            assert!(token_index.is_some());
                        }
                        "cli.duplicate_option" => {
                            assert!(command.is_some());
                            assert!(field.is_some());
                            assert!(token_index.is_some());
                            assert!(first_token_index.is_some());
                        }
                        "cli.missing_value" | "cli.unexpected_value" => {
                            assert!(command.is_some());
                            assert!(field.is_some());
                            assert!(token_index.is_some());
                        }
                        "cli.invalid_type" => {
                            assert!(command.is_some());
                            assert!(field.is_some());
                            assert!(token_index.is_some());
                            assert!(expected_type.is_some());
                        }
                        "cli.mutually_exclusive" => {
                            assert!(command.is_some());
                            assert!(group.is_some());
                            assert!(fields.as_ref().is_some_and(|f| f.len() >= 2));
                            assert!(token_index.is_some());
                        }
                        "cli.missing_required" => {
                            assert!(command.is_some());
                            assert!(field.is_some());
                        }
                        _ => panic!("unhandled diagnostic code `{code}` in {}", case.id),
                    }
                }
            }
        }
    }

    assert!(saw_help_control, "argv corpus must cover --help/-h");
    assert!(saw_version_control, "argv corpus must cover --version");
    assert!(saw_hostile_key, "argv corpus must cover hostile keys");
    for code in VALID_DIAGNOSTIC_CODES {
        assert!(
            seen_diagnostic_codes.contains(*code),
            "argv corpus missing diagnostic code {code}"
        );
    }
}

#[test]
fn usage_facts_and_payload_vectors_validate_against_contracts_and_schema() {
    let (root, manifest) = load_manifest();
    assert!(!manifest.usage_facts.is_empty());
    assert!(!manifest.payload_vectors.is_empty());

    let schema_raw = read_text(&root.join(&manifest.canon_schema));
    let schema_json: Value = serde_json::from_str(&schema_raw).expect("valid schema JSON");
    let validator = jsonschema::validator_for(&schema_json).expect("schema must compile");

    for rel_path in &manifest.usage_facts {
        let raw = read_text(&root.join(rel_path));
        let facts: UsageFactsFile = serde_json::from_str(&raw)
            .unwrap_or_else(|err| panic!("invalid usage facts {rel_path}: {err}"));
        let contract_raw = read_text(&root.join(&facts.contract));
        let contract = decode_strict_json(&contract_raw).expect("contract must decode");
        assert_eq!(
            fingerprint_v1(&contract).expect("fingerprint"),
            facts.contract_sha256
        );
        assert!(facts.nodes.iter().any(|n| n.kind == "root"));
        assert!(facts.nodes.iter().any(|n| n.kind == "leaf"));
        for node in &facts.nodes {
            assert!(!node.intent.is_empty());
            if node.kind == "root" {
                assert!(node.path.is_empty(), "root usage node must have empty path");
                assert!(
                    !node.subcommands.is_empty(),
                    "root usage node must list subcommands"
                );
            } else if node.kind == "branch" {
                assert!(!node.path.is_empty());
                assert!(
                    !node.subcommands.is_empty(),
                    "branch usage node {} must list subcommands",
                    node.id
                );
            } else if node.kind == "leaf" {
                let cmd = contract
                    .commands
                    .iter()
                    .find(|c| c.id == node.id)
                    .unwrap_or_else(|| panic!("usage leaf {} missing from contract", node.id));
                assert_eq!(node.path, cmd.path, "path mismatch for {}", node.id);
                assert_eq!(
                    node.description, cmd.description,
                    "description mismatch for {}",
                    node.id
                );
                assert_eq!(node.positionals.len(), cmd.positionals.len());
                for (uf, cp) in node.positionals.iter().zip(&cmd.positionals) {
                    assert_eq!(uf.name, cp.name);
                    assert_eq!(uf.index, cp.index);
                    assert_eq!(uf.rest, cp.rest);
                    assert_eq!(uf.required, cp.arg_type.required);
                    assert_eq!(uf.type_name, cp.arg_type.name);
                }
                assert_eq!(node.flags.len(), cmd.flags.len());
                for (uf, cf) in node.flags.iter().zip(&cmd.flags) {
                    assert_eq!(uf.long, cf.long);
                    assert_eq!(uf.short, cf.short);
                    assert_eq!(uf.name, cf.name);
                    assert_eq!(uf.required, cf.arg_type.required);
                    assert_eq!(uf.list, cf.arg_type.list);
                    assert_eq!(uf.type_name, cf.arg_type.name);
                    let expected_default = cf
                        .default
                        .as_ref()
                        .map(|d| serde_json::to_value(d).expect("FlagDefault serializes to JSON"));
                    assert_eq!(uf.default, expected_default);
                }
                assert_eq!(node.exclusive_groups.len(), cmd.exclusive_groups.len());
                for (ug, cg) in node.exclusive_groups.iter().zip(&cmd.exclusive_groups) {
                    assert_eq!(ug.group, cg.group);
                    assert_eq!(ug.members, cg.members);
                }
            } else {
                panic!("unknown usage node kind `{}`", node.kind);
            }
        }
    }

    let mut saw_valid_payload = false;
    let mut saw_invalid_payload = false;
    for rel_path in &manifest.payload_vectors {
        let raw = read_text(&root.join(rel_path));
        let file: PayloadVectorFile = serde_json::from_str(&raw)
            .unwrap_or_else(|err| panic!("invalid payload vector {rel_path}: {err}"));
        let contract_raw = read_text(&root.join(&file.contract));
        let contract = decode_strict_json(&contract_raw).expect("contract must decode");
        assert_eq!(
            fingerprint_v1(&contract).expect("fingerprint"),
            file.contract_sha256
        );
        let schema_bundle =
            wesley_cli_schema::emit_schemas(&contract).expect("emit schemas for payload contract");

        for case in &file.cases {
            if case.valid {
                saw_valid_payload = true;
            } else {
                saw_invalid_payload = true;
            }

            if case.target == "canon" {
                assert_eq!(
                    validator.is_valid(&case.payload),
                    case.valid,
                    "canon payload {} schema validity mismatch",
                    case.id
                );
                let serialized = serde_json::to_string(&case.payload).expect("serialize");
                let res = decode_strict_json(&serialized).and_then(|c| validate_canon(&c));
                assert_eq!(
                    res.is_ok(),
                    case.valid,
                    "canon payload {} strict decode mismatch: {:?}",
                    case.id,
                    res
                );
                if let (false, Some(expected_cat), Err(err)) =
                    (case.valid, &case.expected_error_category, res)
                {
                    assert_eq!(error_category(&err), expected_cat);
                }
            } else if case.target == "invocation" {
                let inv_validator = jsonschema::validator_for(&schema_bundle.invocation)
                    .expect("compile invocation schema");
                assert_eq!(
                    inv_validator.is_valid(&case.payload),
                    case.valid,
                    "invocation payload {} schema validity mismatch",
                    case.id
                );
            } else if let Some(cmd_id) = case.target.strip_prefix("args:") {
                let cmd_schema = schema_bundle.commands.get(cmd_id).unwrap_or_else(|| {
                    panic!(
                        "payload case {} references unknown command `{cmd_id}`",
                        case.id
                    )
                });
                let cmd_validator =
                    jsonschema::validator_for(cmd_schema).expect("compile command args schema");
                assert_eq!(
                    cmd_validator.is_valid(&case.payload),
                    case.valid,
                    "args payload {} schema validity mismatch",
                    case.id
                );
            } else if let Some(rest) = case.target.strip_prefix("result:") {
                let (res_id, res_ver) = rest.split_once('@').unwrap_or_else(|| {
                    panic!(
                        "payload case {} result target `{}` must have `id@version`",
                        case.id, case.target
                    )
                });
                let result_schema = schema_bundle
                    .results
                    .iter()
                    .find(|r| r.id == res_id && r.version == res_ver)
                    .unwrap_or_else(|| {
                        panic!(
                            "payload case {} references unknown result `{res_id}@{res_ver}`",
                            case.id
                        )
                    });
                let res_validator = jsonschema::validator_for(&result_schema.schema)
                    .expect("compile result schema");
                assert_eq!(
                    res_validator.is_valid(&case.payload),
                    case.valid,
                    "result payload {} schema validity mismatch",
                    case.id
                );
            } else {
                panic!(
                    "unknown payload target `{}` in case `{}`",
                    case.target, case.id
                );
            }
        }
    }

    assert!(saw_valid_payload && saw_invalid_payload);
    // Sanity-check sha256 helper on schema bytes
    assert_eq!(sha256_hex(schema_raw.as_bytes()).len(), 64);
}
