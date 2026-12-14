//! Cross-emitter TypeScript-versus-Rust differential conformance harness for `corpus/cli-v1`.
//!
//! Compiles and executes BOTH:
//! - `wesley_cli_typescript::emit_typescript(&canon)` under `bun` and `node`
//! - `wesley_cli_rust::emit(&canon, Target::Standalone)` compiled once per contract with
//!   `rustc --edition=2024 -Dwarnings` (`std`-only)
//!
//! # Explicit Normalization Contract
//!
//! Both emitters are normalized to the exact same JSON shape before comparison, with no
//! silent type coercions or weakened expectations:
//!
//! 1. **Command invocation**:
//!    `{ "kind": "command", "command": "<id>", "args": { <canonical GraphQL camelCase field names, absent optionals omitted> } }`
//!    - Rust `snake_case` struct fields map 1:1 to canonical GraphQL camelCase field names.
//!    - Rust `Option::None` is omitted just like TypeScript `undefined`.
//!    - Rust enum variants map to their canonical GraphQL enum member strings (`"FAST"`, `"FULL"`).
//!    - Primitive types are never coerced (booleans stay booleans, ints stay JSON integers, strings stay strings).
//! 2. **Help control action**:
//!    `{ "kind": "help", "command": "<id or null>", "usageFacts": { ... } }`
//!    - Root node `""` normalizes to `"command": null` in both TS and Rust.
//!    - Usage text is verified for `nonEmpty`, `lfOnly`, `noAnsi`, `matchesRenderUsage`, and
//!      every semantic fact declared in the contract's `corpus/cli-v1/usage/*.json` file.
//! 3. **Version control action**:
//!    `{ "kind": "version", "version": "<semver>" }`
//! 4. **Diagnostic error**:
//!    `{ "kind": "error", "diagnostic": { "code": "...", ...exact RFC 0001 Table 4.1 fields... } }`
//!    - Rust `snake_case` diagnostic fields (`token_index`, `first_token_index`, `command_prefix`,
//!      `expected_type`) map 1:1 to RFC 0001 Table 4.1 camelCase keys (`tokenIndex`,
//!      `firstTokenIndex`, `commandPrefix`, `expectedType`).
//!    - Absent optional fields on `cli.unexpected_control` are omitted in both emitters.
//!    - Neither emitter may leak NUL bytes (`\0`) in error `message` or `usage`.
//! 5. **Invalid-token input boundary**:
//!    - Non-UTF-8 `argvHexTokens` (e.g. `"ff"`): Rust receives `OsString::from_vec(vec![0xff])`
//!      via `parse_cli_os`; JS/TS receives lone UTF-16 surrogate `"\uD800"` because JS strings
//!      cannot hold raw invalid UTF-8 bytes. Both must reject with `cli.invalid_token` at the
//!      exact same `tokenIndex`.
//!    - NUL-byte `argvHexTokens` (e.g. `"00"`): both receive the NUL-containing string and must
//!      reject with `cli.invalid_token` at the exact same `tokenIndex`.
//! 6. **Schemas & payload validation**:
//!    - `invocationSchema`, `commandArgSchemas`, and `resultSchemas` must be JSON-value equal
//!      between TS (Bun), TS (Node), and Rust.
//!    - All `corpus/cli-v1/payloads/*.json` vectors must produce identical
//!      Draft 2020-12 validation outcomes across TS and Rust and match the corpus oracle.

use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;
use wesley_cli_canon::{CanonV1, decode_strict_json, fingerprint_v1};
use wesley_cli_rust::{Target, emit as emit_rust};
use wesley_cli_typescript::{TypeScriptBundle, emit_typescript};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum VectorOutcome {
    Pass,
    Fail { reason: String },
    Unsupported { reason: String },
    Untested { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum VectorCategory {
    Argv,
    Usage,
    Payload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct VectorResult {
    id: String,
    group: String,
    category: VectorCategory,
    contract: String,
    outcome: VectorOutcome,
    expected: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    ts_bun: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ts_node: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rust: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct DifferentialSummary {
    total: usize,
    pass: usize,
    fail: usize,
    unsupported: usize,
    untested: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct NormalizationContract {
    version: &'static str,
    rules: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct DifferentialReport {
    corpus_version: String,
    format: String,
    profile: String,
    normalization_contract: NormalizationContract,
    summary: DifferentialSummary,
    vectors: Vec<VectorResult>,
}

struct VectorKey<'a> {
    group: &'a str,
    id: &'a str,
    category: VectorCategory,
    contract: &'a str,
}

struct ObservedOutcomes {
    ts_bun: Option<Value>,
    ts_node: Option<Value>,
    rust: Option<Value>,
}

impl DifferentialReport {
    fn new(manifest: &Value) -> Self {
        let corpus_version = manifest
            .get("corpusVersion")
            .and_then(Value::as_str)
            .expect("manifest.corpusVersion")
            .to_owned();
        let format = manifest
            .get("format")
            .and_then(Value::as_str)
            .expect("manifest.format")
            .to_owned();
        let profile = manifest
            .get("profile")
            .and_then(Value::as_str)
            .expect("manifest.profile")
            .to_owned();

        Self {
            corpus_version,
            format,
            profile,
            normalization_contract: NormalizationContract {
                version: "1.0.0",
                rules: vec![
                    "command: Rust snake_case field names map 1:1 to canonical GraphQL camelCase field names; absent optionals are omitted in both TS and Rust",
                    "command: Rust enum variants map to canonical GraphQL enum member strings without type coercion",
                    "help: root node '' normalizes to command=null; usage text is normalized to structured usageFacts verified against corpus node metadata",
                    "version: { kind: 'version', version: '<semver>' }",
                    "error: Rust snake_case diagnostic fields map 1:1 to exact RFC 0001 Table 4.1 camelCase keys; absent optional fields are omitted; no NUL byte leakage in message/usage",
                    "invalid_token: non-UTF-8 hex tokens use OsString::from_vec in Rust and lone UTF-16 surrogate \\uD800 in JS/TS",
                    "schemas: exact JSON value equality of invocationSchema, commandArgSchemas, and resultSchemas between TS (Bun), TS (Node), and Rust",
                ],
            },
            summary: DifferentialSummary::default(),
            vectors: Vec::new(),
        }
    }

    fn register_untested(&mut self, key: VectorKey<'_>, expected: Value) {
        self.vectors.push(VectorResult {
            id: key.id.to_owned(),
            group: key.group.to_owned(),
            category: key.category,
            contract: key.contract.to_owned(),
            outcome: VectorOutcome::Untested {
                reason: "registered from manifest; not yet executed".to_owned(),
            },
            expected,
            ts_bun: None,
            ts_node: None,
            rust: None,
        });
    }

    fn record_result(
        &mut self,
        group: &str,
        id: &str,
        observed: ObservedOutcomes,
        outcome: VectorOutcome,
    ) {
        let entry = self
            .vectors
            .iter_mut()
            .find(|v| v.group == group && v.id == id)
            .unwrap_or_else(|| panic!("attempted to record unregistered vector `{group}::{id}`"));
        entry.ts_bun = observed.ts_bun;
        entry.ts_node = observed.ts_node;
        entry.rust = observed.rust;
        entry.outcome = outcome;
    }

    fn finalize(&mut self) {
        let mut summary = DifferentialSummary {
            total: self.vectors.len(),
            ..DifferentialSummary::default()
        };
        for vec_res in &self.vectors {
            match &vec_res.outcome {
                VectorOutcome::Pass => summary.pass += 1,
                VectorOutcome::Fail { .. } => summary.fail += 1,
                VectorOutcome::Unsupported { .. } => summary.unsupported += 1,
                VectorOutcome::Untested { .. } => summary.untested += 1,
            }
        }
        self.summary = summary;
    }
}

fn compare_outcomes(
    expected: &Value,
    ts_bun: &Value,
    ts_node: &Value,
    rust: &Value,
) -> VectorOutcome {
    if ts_bun != ts_node {
        return VectorOutcome::Fail {
            reason: format!("TS runtime divergence (bun vs node): bun={ts_bun}, node={ts_node}"),
        };
    }
    if ts_bun != rust {
        return VectorOutcome::Fail {
            reason: format!("TS vs Rust divergence: ts={ts_bun}, rust={rust}"),
        };
    }
    if ts_bun != expected {
        return VectorOutcome::Fail {
            reason: format!(
                "TS and Rust agree but diverge from corpus oracle: actual={ts_bun}, expected={expected}"
            ),
        };
    }
    VectorOutcome::Pass
}

#[derive(Debug, Clone)]
struct EmitterSchemas {
    invocation_schema: Value,
    command_arg_schemas: BTreeMap<String, Value>,
    result_schemas: Vec<ExtractedResultSchema>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExtractedResultSchema {
    id: String,
    version: String,
    root_type: String,
    schema: Value,
}

#[derive(Debug)]
struct ContractExecution {
    argv_outcomes: BTreeMap<String, Value>,
    usage_texts: BTreeMap<String, String>,
    usage_fallbacks: BTreeMap<String, bool>,
    schemas: EmitterSchemas,
}

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/cli-v1")
        .join(rel)
}

fn corpus_canon(rel: &str) -> CanonV1 {
    let raw = fs::read_to_string(corpus_path(rel)).expect("corpus canon should exist");
    decode_strict_json(&raw).expect("corpus canon should decode strictly")
}

fn corpus_json(rel: &str) -> Value {
    let raw = fs::read_to_string(corpus_path(rel)).expect("corpus json should exist");
    serde_json::from_str(&raw).expect("corpus json should parse")
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let (pairs, rem) = hex.as_bytes().as_chunks::<2>();
    assert!(rem.is_empty(), "hex token must have even length: {hex:?}");
    pairs
        .iter()
        .map(|pair| {
            let s = std::str::from_utf8(pair).expect("ASCII hex pair");
            u8::from_str_radix(s, 16).expect("valid hex byte")
        })
        .collect()
}

fn normalize_usage_facts(node: &Value, text: &str, matches_render_usage: bool) -> Value {
    let intent = node
        .get("intent")
        .and_then(Value::as_str)
        .expect("node intent");

    let has_description = match node.get("description").and_then(Value::as_str) {
        Some(desc) => Value::Bool(text.contains(desc)),
        None => Value::Null,
    };

    let mut subcommands = Map::new();
    for sub in node
        .get("subcommands")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let s = sub.as_str().expect("subcommand str");
        subcommands.insert(s.to_owned(), Value::Bool(text.contains(s)));
    }

    let mut positionals = Map::new();
    for pos in node
        .get("positionals")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = pos.get("name").and_then(Value::as_str).expect("pos name");
        positionals.insert(name.to_owned(), Value::Bool(text.contains(name)));
    }

    let mut flags = Map::new();
    let mut shorts = Map::new();
    for flag in node
        .get("flags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let long = flag.get("long").and_then(Value::as_str).expect("flag long");
        flags.insert(long.to_owned(), Value::Bool(text.contains(long)));
        if let Some(short) = flag.get("short").and_then(Value::as_str) {
            shorts.insert(short.to_owned(), Value::Bool(text.contains(short)));
        }
    }

    let mut exclusive_groups = Map::new();
    for grp in node
        .get("exclusiveGroups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let gname = grp.get("group").and_then(Value::as_str).expect("group");
        let mut grp_facts = Map::new();
        grp_facts.insert("groupName".to_owned(), Value::Bool(text.contains(gname)));
        for member in grp
            .get("members")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let m = member.as_str().expect("member");
            grp_facts.insert(format!("member:{m}"), Value::Bool(text.contains(m)));
        }
        exclusive_groups.insert(gname.to_owned(), Value::Object(grp_facts));
    }

    json!({
        "nonEmpty": !text.is_empty(),
        "lfOnly": !text.contains('\r'),
        "noAnsi": !text.contains('\x1b'),
        "matchesRenderUsage": matches_render_usage,
        "hasIntent": text.contains(intent),
        "hasDescription": has_description,
        "subcommands": subcommands,
        "positionals": positionals,
        "flags": flags,
        "shorts": shorts,
        "exclusiveGroups": exclusive_groups,
    })
}

fn expected_usage_facts_for_node(node: &Value) -> Value {
    let has_description = match node.get("description").and_then(Value::as_str) {
        Some(_) => Value::Bool(true),
        None => Value::Null,
    };

    let mut subcommands = Map::new();
    for sub in node
        .get("subcommands")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let s = sub.as_str().expect("subcommand str");
        subcommands.insert(s.to_owned(), Value::Bool(true));
    }

    let mut positionals = Map::new();
    for pos in node
        .get("positionals")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = pos.get("name").and_then(Value::as_str).expect("pos name");
        positionals.insert(name.to_owned(), Value::Bool(true));
    }

    let mut flags = Map::new();
    let mut shorts = Map::new();
    for flag in node
        .get("flags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let long = flag.get("long").and_then(Value::as_str).expect("flag long");
        flags.insert(long.to_owned(), Value::Bool(true));
        if let Some(short) = flag.get("short").and_then(Value::as_str) {
            shorts.insert(short.to_owned(), Value::Bool(true));
        }
    }

    let mut exclusive_groups = Map::new();
    for grp in node
        .get("exclusiveGroups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let gname = grp.get("group").and_then(Value::as_str).expect("group");
        let mut grp_facts = Map::new();
        grp_facts.insert("groupName".to_owned(), Value::Bool(true));
        for member in grp
            .get("members")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let m = member.as_str().expect("member");
            grp_facts.insert(format!("member:{m}"), Value::Bool(true));
        }
        exclusive_groups.insert(gname.to_owned(), Value::Object(grp_facts));
    }

    json!({
        "nonEmpty": true,
        "lfOnly": true,
        "noAnsi": true,
        "matchesRenderUsage": true,
        "hasIntent": true,
        "hasDescription": has_description,
        "subcommands": subcommands,
        "positionals": positionals,
        "flags": flags,
        "shorts": shorts,
        "exclusiveGroups": exclusive_groups,
    })
}

fn expected_normalized_argv_outcome(
    contract: &str,
    outcome: &Value,
    usage_nodes_by_id: &BTreeMap<(String, String), Value>,
) -> Value {
    let kind = outcome
        .get("kind")
        .and_then(Value::as_str)
        .expect("outcome.kind");
    match kind {
        "invocation" => json!({
            "kind": "command",
            "command": outcome.get("command").expect("outcome.command"),
            "args": outcome.get("args").expect("outcome.args"),
        }),
        "control" => {
            let action = outcome
                .get("action")
                .and_then(Value::as_str)
                .expect("outcome.action");
            match action {
                "help" => {
                    let node_id = outcome
                        .get("node")
                        .and_then(Value::as_str)
                        .expect("outcome.node");
                    let command = if node_id.is_empty() {
                        Value::Null
                    } else {
                        Value::String(node_id.to_owned())
                    };
                    let usage_facts = if let Some(node) =
                        usage_nodes_by_id.get(&(contract.to_owned(), node_id.to_owned()))
                    {
                        expected_usage_facts_for_node(node)
                    } else {
                        json!({
                            "nonEmpty": true,
                            "lfOnly": true,
                            "noAnsi": true,
                            "matchesRenderUsage": true,
                        })
                    };
                    json!({
                        "kind": "help",
                        "command": command,
                        "usageFacts": usage_facts,
                    })
                }
                "version" => json!({
                    "kind": "version",
                    "version": outcome.get("version").expect("outcome.version"),
                }),
                other => panic!("unexpected control action: {other}"),
            }
        }
        "diagnostic" => {
            let mut diag = Map::new();
            for key in [
                "code",
                "tokenIndex",
                "firstTokenIndex",
                "command",
                "commandPrefix",
                "field",
                "group",
                "fields",
                "expectedType",
            ] {
                if let Some(val) = outcome.get(key) {
                    diag.insert(key.to_owned(), val.clone());
                }
            }
            json!({
                "kind": "error",
                "diagnostic": Value::Object(diag),
            })
        }
        other => panic!("unexpected corpus outcome kind: {other}"),
    }
}

fn normalize_raw_argv_outcome(
    contract: &str,
    raw: &Value,
    usage_nodes_by_id: &BTreeMap<(String, String), Value>,
) -> Value {
    let kind = raw.get("kind").and_then(Value::as_str).expect("raw.kind");
    match kind {
        "command" | "version" | "error" => raw.clone(),
        "help" => {
            let command = raw.get("command").cloned().unwrap_or(Value::Null);
            let node_id = command.as_str().unwrap_or("");
            let text = raw.get("text").and_then(Value::as_str).expect("help.text");
            let matches_render = raw
                .get("matchesRenderUsage")
                .and_then(Value::as_bool)
                .expect("help.matchesRenderUsage");
            let usage_facts = if let Some(node) =
                usage_nodes_by_id.get(&(contract.to_owned(), node_id.to_owned()))
            {
                normalize_usage_facts(node, text, matches_render)
            } else {
                json!({
                    "nonEmpty": !text.is_empty(),
                    "lfOnly": !text.contains('\r'),
                    "noAnsi": !text.contains('\x1b'),
                    "matchesRenderUsage": matches_render,
                })
            };
            json!({
                "kind": "help",
                "command": command,
                "usageFacts": usage_facts,
            })
        }
        other => panic!("unexpected raw outcome kind: {other}"),
    }
}

fn write_ts_bundle(dir: &Path, bundle: &TypeScriptBundle) {
    fs::write(dir.join("cli.types.ts"), &bundle.types_ts).expect("write cli.types.ts");
    fs::write(dir.join("cli.parser.ts"), &bundle.parser_ts).expect("write cli.parser.ts");
    fs::write(dir.join("cli.schemas.ts"), &bundle.schemas_ts).expect("write cli.schemas.ts");
}

struct ContractRunInput<'a> {
    contract: &'a str,
    canon: &'a CanonV1,
    argv_cases: &'a [Value],
    usage_nodes: &'a [Value],
    usage_nodes_by_id: &'a BTreeMap<(String, String), Value>,
}

fn run_ts_contract(input: &ContractRunInput<'_>, runtime: &str) -> ContractExecution {
    let bundle = emit_typescript(input.canon).expect("emit_typescript should succeed");
    let dir = tempdir().expect("tempdir for ts");
    write_ts_bundle(dir.path(), &bundle);

    let cases_json = serde_json::to_string(input.argv_cases).expect("serialize argv cases");
    let usage_ids: Vec<&str> = input
        .usage_nodes
        .iter()
        .map(|n| n.get("id").and_then(Value::as_str).expect("node id"))
        .collect();
    let usage_ids_json = serde_json::to_string(&usage_ids).expect("serialize usage ids");

    let script = format!(
        r#"import {{ parseCli, renderUsage }} from "./cli.parser.ts";
import {{ commandArgSchemas, invocationSchema, resultSchemas }} from "./cli.schemas.ts";

const cases = {cases_json};
const usageIds = {usage_ids_json};

const argvOutcomes = {{}};
for (const c of cases) {{
  let argv;
  if (Array.isArray(c.argvHexTokens) && c.argvHexTokens.length > 0) {{
    argv = c.argvHexTokens.map((hex) => {{
      if (hex === "00") return "\0";
      if (hex === "ff") return "\uD800";
      return Buffer.from(hex, "hex").toString("utf8");
    }});
  }} else {{
    argv = c.argv;
  }}

  const res = parseCli(argv);
  if (res.ok) {{
    if (res.value.kind === "command") {{
      argvOutcomes[c.id] = {{
        kind: "command",
        command: res.value.invocation.command,
        args: res.value.invocation.args,
      }};
    }} else if (res.value.kind === "help") {{
      const lookupId = res.value.command === null ? undefined : res.value.command;
      argvOutcomes[c.id] = {{
        kind: "help",
        command: res.value.command,
        text: res.value.text,
        matchesRenderUsage: res.value.text === renderUsage(lookupId),
      }};
    }} else if (res.value.kind === "version") {{
      argvOutcomes[c.id] = {{
        kind: "version",
        version: res.value.version,
      }};
    }} else {{
      throw new Error(`unexpected ok kind: ${{JSON.stringify(res.value)}}`);
    }}
  }} else {{
    if (res.error.message.includes("\0") || res.error.usage.includes("\0")) {{
      throw new Error(`NUL byte leaked in error message/usage for case ${{c.id}}`);
    }}
    const d = res.error.diagnostic;
    const diag = {{ code: d.code }};
    for (const k of ["tokenIndex", "firstTokenIndex", "command", "commandPrefix", "field", "group", "fields", "expectedType"]) {{
      if (d[k] !== undefined) {{
        diag[k] = d[k];
      }}
    }}
    argvOutcomes[c.id] = {{
      kind: "error",
      diagnostic: diag,
    }};
  }}
}}

const usageTexts = {{}};
const usageFallbacks = {{}};
if (usageIds.length > 0) {{
  const rootUsage = renderUsage();
  usageFallbacks.empty = renderUsage("") === rootUsage;
  usageFallbacks.unknown = renderUsage("unknown") === rootUsage;
  usageFallbacks.hostile = renderUsage("__proto__") === rootUsage;
  for (const id of usageIds) {{
    usageTexts[id] = renderUsage(id === "" ? undefined : id);
  }}
}}

console.log(JSON.stringify({{
  argvOutcomes,
  usageTexts,
  usageFallbacks,
  schemas: {{
    invocationSchema,
    commandArgSchemas,
    resultSchemas,
  }},
}}));
"#
    );

    let script_path = dir.path().join("driver.ts");
    fs::write(&script_path, script).expect("write ts driver");

    let output = Command::new(runtime)
        .arg(&script_path)
        .current_dir(dir.path())
        .output()
        .unwrap_or_else(|err| panic!("failed to spawn {runtime}: {err}"));
    assert!(
        output.status.success(),
        "{runtime} differential driver failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );

    let parsed: Value = serde_json::from_slice(&output.stdout).expect("parse TS driver JSON");
    parse_contract_execution(input.contract, &parsed, input.usage_nodes_by_id)
}

fn parse_contract_execution(
    contract: &str,
    parsed: &Value,
    usage_nodes_by_id: &BTreeMap<(String, String), Value>,
) -> ContractExecution {
    let mut argv_outcomes = BTreeMap::new();
    for (id, raw) in parsed
        .get("argvOutcomes")
        .and_then(Value::as_object)
        .expect("argvOutcomes object")
    {
        argv_outcomes.insert(
            id.clone(),
            normalize_raw_argv_outcome(contract, raw, usage_nodes_by_id),
        );
    }

    let mut usage_texts = BTreeMap::new();
    for (id, text) in parsed
        .get("usageTexts")
        .and_then(Value::as_object)
        .expect("usageTexts object")
    {
        usage_texts.insert(id.clone(), text.as_str().expect("usage text").to_owned());
    }

    let mut usage_fallbacks = BTreeMap::new();
    for (k, v) in parsed
        .get("usageFallbacks")
        .and_then(Value::as_object)
        .expect("usageFallbacks object")
    {
        usage_fallbacks.insert(k.clone(), v.as_bool().expect("fallback bool"));
    }

    let schemas_obj = parsed.get("schemas").expect("schemas object");
    let invocation_schema = schemas_obj
        .get("invocationSchema")
        .expect("invocationSchema")
        .clone();

    let mut command_arg_schemas = BTreeMap::new();
    for (cmd_id, schema) in schemas_obj
        .get("commandArgSchemas")
        .and_then(Value::as_object)
        .expect("commandArgSchemas object")
    {
        command_arg_schemas.insert(cmd_id.clone(), schema.clone());
    }

    let mut result_schemas = Vec::new();
    for entry in schemas_obj
        .get("resultSchemas")
        .and_then(Value::as_array)
        .expect("resultSchemas array")
    {
        result_schemas.push(ExtractedResultSchema {
            id: entry
                .get("id")
                .and_then(Value::as_str)
                .expect("id")
                .to_owned(),
            version: entry
                .get("version")
                .and_then(Value::as_str)
                .expect("version")
                .to_owned(),
            root_type: entry
                .get("rootType")
                .and_then(Value::as_str)
                .expect("rootType")
                .to_owned(),
            schema: entry.get("schema").expect("schema").clone(),
        });
    }

    ContractExecution {
        argv_outcomes,
        usage_texts,
        usage_fallbacks,
        schemas: EmitterSchemas {
            invocation_schema,
            command_arg_schemas,
            result_schemas,
        },
    }
}

fn rust_json_helpers() -> &'static str {
    r#"
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[allow(dead_code)]
fn json_str_vec(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|s| json_escape(s)).collect();
    format!("[{}]", inner.join(","))
}

fn json_static_str_vec(items: &[&str]) -> String {
    let inner: Vec<String> = items.iter().map(|s| json_escape(s)).collect();
    format!("[{}]", inner.join(","))
}

fn json_obj(fields: Vec<(&str, String)>) -> String {
    let inner: Vec<String> = fields
        .into_iter()
        .map(|(k, v)| format!("{}:{}", json_escape(k), v))
        .collect();
    format!("{{{}}}", inner.join(","))
}

fn serialize_diagnostic(diag: &generated::CliDiagnostic) -> String {
    use generated::CliDiagnostic;
    let mut fields: Vec<(&str, String)> = vec![("code", json_escape(diag.code()))];
    match diag {
        CliDiagnostic::InvalidToken { token_index } => {
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::MissingCommand { command_prefix } => {
            fields.push(("commandPrefix", json_escape(command_prefix)));
        }
        CliDiagnostic::UnknownCommand {
            command_prefix,
            token_index,
        } => {
            fields.push(("commandPrefix", json_escape(command_prefix)));
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::UnexpectedControl {
            command,
            command_prefix,
            token_index,
        } => {
            if let Some(cmd) = command {
                fields.push(("command", json_escape(cmd)));
            }
            if let Some(prefix) = command_prefix {
                fields.push(("commandPrefix", json_escape(prefix)));
            }
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::UnknownOption {
            command,
            token_index,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::DuplicateOption {
            command,
            field,
            token_index,
            first_token_index,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("field", json_escape(field)));
            fields.push(("tokenIndex", token_index.to_string()));
            fields.push(("firstTokenIndex", first_token_index.to_string()));
        }
        CliDiagnostic::MissingValue {
            command,
            field,
            token_index,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("field", json_escape(field)));
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::UnexpectedValue {
            command,
            field,
            token_index,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("field", json_escape(field)));
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::InvalidType {
            command,
            field,
            token_index,
            expected_type,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("field", json_escape(field)));
            fields.push(("tokenIndex", token_index.to_string()));
            fields.push(("expectedType", json_escape(expected_type)));
        }
        CliDiagnostic::UnexpectedPositional {
            command,
            token_index,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::MutuallyExclusive {
            command,
            group,
            fields: conflict_fields,
            token_index,
        } => {
            fields.push(("command", json_escape(command)));
            fields.push(("group", json_escape(group)));
            fields.push(("fields", json_static_str_vec(conflict_fields)));
            fields.push(("tokenIndex", token_index.to_string()));
        }
        CliDiagnostic::MissingRequired { command, field } => {
            fields.push(("command", json_escape(command)));
            fields.push(("field", json_escape(field)));
        }
    }
    json_obj(fields)
}

fn serialize_result(res: Result<generated::CliAction, generated::CliError>) -> String {
    match res {
        Ok(generated::CliAction::Command(args)) => {
            let (cmd_id, args_json) = serialize_cli_args(&args);
            json_obj(vec![
                ("kind", json_escape("command")),
                ("command", json_escape(cmd_id)),
                ("args", args_json),
            ])
        }
        Ok(generated::CliAction::Help { command, text }) => {
            let cmd_json = match command {
                Some(c) => json_escape(c),
                None => "null".to_owned(),
            };
            let matches_render = text == generated::render_usage(command);
            json_obj(vec![
                ("kind", json_escape("help")),
                ("command", cmd_json),
                ("text", json_escape(&text)),
                ("matchesRenderUsage", matches_render.to_string()),
            ])
        }
        Ok(generated::CliAction::Version { version }) => json_obj(vec![
            ("kind", json_escape("version")),
            ("version", json_escape(version)),
        ]),
        Err(err) => {
            assert!(
                !err.message.contains('\0') && !err.usage.contains('\0'),
                "NUL byte leaked in Rust error message or usage"
            );
            json_obj(vec![
                ("kind", json_escape("error")),
                ("diagnostic", serialize_diagnostic(&err.diagnostic)),
            ])
        }
    }
}
"#
}

fn rust_qw_args_serializer() -> &'static str {
    r#"
fn serialize_cli_args(args: &generated::CliArgs) -> (&'static str, String) {
    match args {
        generated::CliArgs::Install(a) => {
            let mut fields = vec![
                ("allowDirty", a.allow_dirty.to_string()),
                ("quiet", a.quiet.to_string()),
                ("skipSync", a.skip_sync.to_string()),
            ];
            if let Some(v) = &a.lock {
                fields.push(("lock", json_escape(v)));
            }
            if let Some(v) = &a.manifest_flag {
                fields.push(("manifestFlag", json_escape(v)));
            }
            if let Some(v) = &a.manifest_pos {
                fields.push(("manifestPos", json_escape(v)));
            }
            if let Some(v) = &a.root {
                fields.push(("root", json_escape(v)));
            }
            ("install", json_obj(fields))
        }
        generated::CliArgs::WarpspaceVerify(a) => {
            let mode = match a.mode {
                generated::VerifyMode::Fast => "FAST",
                generated::VerifyMode::Full => "FULL",
            };
            (
                "warpspace.verify",
                json_obj(vec![
                    ("mode", json_escape(mode)),
                    ("roots", json_str_vec(&a.roots)),
                ]),
            )
        }
    }
}
"#
}

fn rust_numeric_args_serializer() -> &'static str {
    r#"
fn serialize_cli_args(args: &generated::CliArgs) -> (&'static str, String) {
    match args {
        generated::CliArgs::Calc(a) => {
            let mut fields = vec![
                ("max", a.max.to_string()),
                ("min", a.min.to_string()),
                ("value", a.value.to_string()),
            ];
            if let Some(v) = &a.extra {
                fields.push(("extra", json_str_vec(v)));
            }
            if let Some(v) = &a.tags {
                fields.push(("tags", json_str_vec(v)));
            }
            ("calc", json_obj(fields))
        }
    }
}
"#
}

fn rust_gh_wait_args_serializer() -> &'static str {
    r#"
fn serialize_cli_args(args: &generated::CliArgs) -> (&'static str, String) {
    match args {
        generated::CliArgs::Checks(a) => (
            "checks",
            json_obj(vec![
                ("head", json_escape(&a.head)),
                ("timeout", a.timeout.to_string()),
                ("url", json_escape(&a.url)),
            ]),
        ),
        generated::CliArgs::Review(a) => (
            "review",
            json_obj(vec![
                ("by", json_escape(&a.by)),
                ("head", json_escape(&a.head)),
                ("timeout", a.timeout.to_string()),
                ("url", json_escape(&a.url)),
            ]),
        ),
    }
}
"#
}

fn run_rust_contract(input: &ContractRunInput<'_>, args_serializer: &str) -> ContractExecution {
    let expected_fp = fingerprint_v1(input.canon).expect("canon fingerprint");
    let generated_source =
        emit_rust(input.canon, Target::Standalone).expect("emit_rust standalone should succeed");

    let mut driver = String::new();
    driver.push_str("mod generated;\n");
    driver.push_str(rust_json_helpers());
    driver.push_str(args_serializer);
    let _ = writeln!(
        driver,
        "\nfn s(items: &[&str]) -> Vec<String> {{ items.iter().map(|v| (*v).to_owned()).collect() }}\n\
         fn main() {{\n\
         \x20   assert_eq!(generated::FINGERPRINT, {expected_fp:?}, \"standalone fingerprint mismatch\");\n\
         \x20   let mut argv_entries: Vec<(String, String)> = Vec::new();"
    );

    for case in input.argv_cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        if let Some(hex_tokens) = case.get("argvHexTokens").and_then(Value::as_array) {
            let byte_vecs: Vec<Vec<u8>> = hex_tokens
                .iter()
                .map(|v| decode_hex_bytes(v.as_str().expect("hex string")))
                .collect();
            if byte_vecs.iter().all(|b| std::str::from_utf8(b).is_ok()) {
                let rendered: Vec<String> = byte_vecs
                    .iter()
                    .map(|b| format!("{:?}", std::str::from_utf8(b).expect("utf8")))
                    .collect();
                let _ = writeln!(
                    driver,
                    "    {{\n\
                     \x20       let argv = s(&[{}]);\n\
                     \x20       let res = generated::parse(&argv);\n\
                     \x20       let os_argv: Vec<std::ffi::OsString> = argv.iter().map(std::ffi::OsString::from).collect();\n\
                     \x20       assert_eq!(res, generated::parse_cli_os(&os_argv), \"parse vs parse_cli_os mismatch for {id}\");\n\
                     \x20       argv_entries.push(({id:?}.to_owned(), serialize_result(res)));\n\
                     \x20   }}",
                    rendered.join(", ")
                );
            } else {
                let rendered_unix: Vec<String> = byte_vecs
                    .iter()
                    .map(|b| format!("std::ffi::OsString::from_vec(vec!{b:?})"))
                    .collect();
                let rendered_windows: Vec<String> = byte_vecs
                    .iter()
                    .map(|b| match std::str::from_utf8(b) {
                        Ok(s) => format!("std::ffi::OsString::from({s:?})"),
                        Err(_) => "std::ffi::OsString::from_wide(&[0xD800])".to_owned(),
                    })
                    .collect();
                let _ = writeln!(
                    driver,
                    "    #[cfg(unix)]\n\
                     \x20   {{\n\
                     \x20       use std::os::unix::ffi::OsStringExt;\n\
                     \x20       let os_argv = vec![{}];\n\
                     \x20       let res = generated::parse_cli_os(&os_argv);\n\
                     \x20       argv_entries.push(({id:?}.to_owned(), serialize_result(res)));\n\
                     \x20   }}\n\
                     \x20   #[cfg(windows)]\n\
                     \x20   {{\n\
                     \x20       use std::os::windows::ffi::OsStringExt;\n\
                     \x20       let os_argv = vec![{}];\n\
                     \x20       let res = generated::parse_cli_os(&os_argv);\n\
                     \x20       argv_entries.push(({id:?}.to_owned(), serialize_result(res)));\n\
                     \x20   }}",
                    rendered_unix.join(", "),
                    rendered_windows.join(", ")
                );
            }
        } else {
            let argv = case
                .get("argv")
                .and_then(Value::as_array)
                .expect("argv array");
            let rendered: Vec<String> = argv
                .iter()
                .map(|v| format!("{:?}", v.as_str().expect("argv str")))
                .collect();
            let _ = writeln!(
                driver,
                "    argv_entries.push(({id:?}.to_owned(), serialize_result(generated::parse(&s(&[{}])))));",
                rendered.join(", ")
            );
        }
    }

    if input.usage_nodes.is_empty() {
        driver.push_str(
            "    let usage_entries: Vec<(String, String)> = Vec::new();\n\
             \x20   let fallback_entries: Vec<(&str, String)> = Vec::new();\n",
        );
    } else {
        driver.push_str(
            "    let mut usage_entries: Vec<(String, String)> = Vec::new();\n\
             \x20   let mut fallback_entries: Vec<(&str, String)> = Vec::new();\n\
             \x20   let root_usage = generated::render_usage(None);\n\
             \x20   fallback_entries.push((\"empty\", (generated::render_usage(Some(\"\")) == root_usage).to_string()));\n\
             \x20   fallback_entries.push((\"unknown\", (generated::render_usage(Some(\"unknown\")) == root_usage).to_string()));\n\
             \x20   fallback_entries.push((\"hostile\", (generated::render_usage(Some(\"__proto__\")) == root_usage).to_string()));\n",
        );
        for node in input.usage_nodes {
            let id = node.get("id").and_then(Value::as_str).expect("node id");
            let arg = if id.is_empty() {
                "None".to_owned()
            } else {
                format!("Some({id:?})")
            };
            let _ = writeln!(
                driver,
                "    usage_entries.push(({id:?}.to_owned(), json_escape(&generated::render_usage({arg}))));"
            );
        }
    }

    driver.push_str(
        "    let argv_json = format!(\"{{{}}}\", argv_entries.iter().map(|(k, v)| format!(\"{}:{v}\", json_escape(k))).collect::<Vec<_>>().join(\",\"));\n\
         \x20   let usage_json = format!(\"{{{}}}\", usage_entries.iter().map(|(k, v)| format!(\"{}:{v}\", json_escape(k))).collect::<Vec<_>>().join(\",\"));\n\
         \x20   let fallback_json = json_obj(fallback_entries);\n\
         \x20   let cmd_schemas_json = format!(\n\
         \x20       \"{{{}}}\",\n\
         \x20       generated::COMMAND_ARG_SCHEMAS\n\
         \x20           .iter()\n\
         \x20           .map(|&(id, schema)| format!(\"{}:{schema}\", json_escape(id)))\n\
         \x20           .collect::<Vec<_>>()\n\
         \x20           .join(\",\")\n\
         \x20   );\n\
         \x20   let result_schemas_json = format!(\n\
         \x20       \"[{}]\",\n\
         \x20       generated::RESULT_SCHEMAS\n\
         \x20           .iter()\n\
         \x20           .map(|entry| json_obj(vec![\n\
         \x20               (\"id\", json_escape(entry.id)),\n\
         \x20               (\"version\", json_escape(entry.version)),\n\
         \x20               (\"rootType\", json_escape(entry.root_type)),\n\
         \x20               (\"schema\", entry.schema_json.to_owned()),\n\
         \x20           ]))\n\
         \x20           .collect::<Vec<_>>()\n\
         \x20           .join(\",\")\n\
         \x20   );\n\
         \x20   let schemas_json = json_obj(vec![\n\
         \x20       (\"invocationSchema\", generated::INVOCATION_SCHEMA_JSON.to_owned()),\n\
         \x20       (\"commandArgSchemas\", cmd_schemas_json),\n\
         \x20       (\"resultSchemas\", result_schemas_json),\n\
         \x20   ]);\n\
         \x20   println!(\"{}\", json_obj(vec![\n\
         \x20       (\"argvOutcomes\", argv_json),\n\
         \x20       (\"usageTexts\", usage_json),\n\
         \x20       (\"usageFallbacks\", fallback_json),\n\
         \x20       (\"schemas\", schemas_json),\n\
         \x20   ]));\n\
         }\n",
    );

    let dir = tempdir().expect("tempdir for rust");
    let gen_path = dir.path().join("generated.rs");
    let main_path = dir.path().join("main.rs");
    let bin_path = dir.path().join("diff_driver");

    fs::write(&gen_path, &generated_source).expect("write generated.rs");
    fs::write(&main_path, &driver).expect("write main.rs");

    let compile = Command::new("rustc")
        .arg("--edition=2024")
        .arg("-Dwarnings")
        .arg(&main_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("invoke rustc");
    assert!(
        compile.status.success(),
        "rustc --edition=2024 -Dwarnings failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
    );

    let run = Command::new(&bin_path)
        .output()
        .expect("run rust differential driver");
    assert!(
        run.status.success(),
        "rust differential driver failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );

    let parsed: Value = serde_json::from_slice(&run.stdout).expect("parse Rust driver JSON");
    parse_contract_execution(input.contract, &parsed, input.usage_nodes_by_id)
}

fn validate_payload_case(schemas: &EmitterSchemas, case: &Value) -> Value {
    let id = case.get("id").and_then(Value::as_str).expect("case id");
    let target = case
        .get("target")
        .and_then(Value::as_str)
        .expect("case target");
    let payload = case.get("payload").expect("case payload");

    let valid = if target == "canon" {
        let raw = serde_json::to_string(payload).expect("serialize canon payload");
        decode_strict_json(&raw).is_ok()
    } else if target == "invocation" {
        let validator = jsonschema::draft202012::new(&schemas.invocation_schema)
            .unwrap_or_else(|e| panic!("case `{id}`: invalid invocation schema: {e}"));
        validator.is_valid(payload)
    } else if let Some(cmd_id) = target.strip_prefix("args:") {
        let schema = schemas
            .command_arg_schemas
            .get(cmd_id)
            .unwrap_or_else(|| panic!("case `{id}`: missing arg schema for `{cmd_id}`"));
        let validator = jsonschema::draft202012::new(schema)
            .unwrap_or_else(|e| panic!("case `{id}`: invalid arg schema for `{cmd_id}`: {e}"));
        validator.is_valid(payload)
    } else if let Some(res_ref) = target.strip_prefix("result:") {
        let (res_id, res_ver) = res_ref
            .split_once('@')
            .unwrap_or_else(|| panic!("case `{id}`: malformed result target `{target}`"));
        let entry = schemas
            .result_schemas
            .iter()
            .find(|r| r.id == res_id && r.version == res_ver)
            .unwrap_or_else(|| {
                panic!("case `{id}`: missing result schema for `{res_id}@{res_ver}`")
            });
        let validator = jsonschema::draft202012::new(&entry.schema)
            .unwrap_or_else(|e| panic!("case `{id}`: invalid result schema: {e}"));
        validator.is_valid(payload)
    } else {
        panic!("case `{id}`: unrecognized payload target `{target}`");
    };

    json!({
        "target": target,
        "valid": valid,
    })
}

fn assert_schemas_identical(
    contract: &str,
    ts_bun: &EmitterSchemas,
    ts_node: &EmitterSchemas,
    rust: &EmitterSchemas,
) {
    assert_eq!(
        ts_bun.invocation_schema, ts_node.invocation_schema,
        "{contract}: TS Bun vs Node invocationSchema mismatch"
    );
    assert_eq!(
        ts_bun.invocation_schema, rust.invocation_schema,
        "{contract}: TS vs Rust invocationSchema mismatch"
    );
    assert_eq!(
        ts_bun.command_arg_schemas, ts_node.command_arg_schemas,
        "{contract}: TS Bun vs Node commandArgSchemas mismatch"
    );
    assert_eq!(
        ts_bun.command_arg_schemas, rust.command_arg_schemas,
        "{contract}: TS vs Rust commandArgSchemas mismatch"
    );
    assert_eq!(
        ts_bun.result_schemas, ts_node.result_schemas,
        "{contract}: TS Bun vs Node resultSchemas mismatch"
    );
    assert_eq!(
        ts_bun.result_schemas, rust.result_schemas,
        "{contract}: TS vs Rust resultSchemas mismatch"
    );
}

#[test]
fn differential_comparator_catches_injected_coordinate_or_default_divergence() {
    // Calibration 1: single mismatched diagnostic tokenIndex must be flagged as Fail.
    let expected_diag = json!({
        "kind": "error",
        "diagnostic": {
            "code": "cli.missing_value",
            "command": "install",
            "field": "root",
            "tokenIndex": 1,
        }
    });
    let rust_wrong_token_index = json!({
        "kind": "error",
        "diagnostic": {
            "code": "cli.missing_value",
            "command": "install",
            "field": "root",
            "tokenIndex": 2,
        }
    });
    let diag_outcome = compare_outcomes(
        &expected_diag,
        &expected_diag,
        &expected_diag,
        &rust_wrong_token_index,
    );
    assert!(
        matches!(diag_outcome, VectorOutcome::Fail { .. }),
        "comparator must flag mismatched diagnostic tokenIndex as Fail, got {diag_outcome:?}"
    );

    // Calibration 2: single mismatched default value must be flagged as Fail.
    let expected_default = json!({
        "kind": "command",
        "command": "install",
        "args": {
            "allowDirty": false,
            "quiet": false,
            "skipSync": false,
        }
    });
    let ts_wrong_default = json!({
        "kind": "command",
        "command": "install",
        "args": {
            "allowDirty": true,
            "quiet": false,
            "skipSync": false,
        }
    });
    let default_outcome = compare_outcomes(
        &expected_default,
        &ts_wrong_default,
        &ts_wrong_default,
        &expected_default,
    );
    assert!(
        matches!(default_outcome, VectorOutcome::Fail { .. }),
        "comparator must flag mismatched default value as Fail, got {default_outcome:?}"
    );

    // Calibration 3: Bun vs Node divergence must also be flagged as Fail.
    let runtime_divergence = compare_outcomes(
        &expected_default,
        &expected_default,
        &ts_wrong_default,
        &expected_default,
    );
    assert!(
        matches!(runtime_divergence, VectorOutcome::Fail { .. }),
        "comparator must flag Bun vs Node divergence as Fail, got {runtime_divergence:?}"
    );

    // Calibration 4: No silent type coercion (string "0" vs integer 0, or explicit null vs omitted optional).
    let expected_int = json!({
        "kind": "command",
        "command": "calc",
        "args": { "value": 0, "max": 2147483647, "min": -2147483648 }
    });
    let coerced_str = json!({
        "kind": "command",
        "command": "calc",
        "args": { "value": "0", "max": 2147483647, "min": -2147483648 }
    });
    assert!(
        matches!(
            compare_outcomes(&expected_int, &expected_int, &expected_int, &coerced_str),
            VectorOutcome::Fail { .. }
        ),
        "comparator must not coerce string '0' to integer 0"
    );
    let explicit_null_optional = json!({
        "kind": "command",
        "command": "calc",
        "args": { "value": 0, "max": 2147483647, "min": -2147483648, "tags": null }
    });
    assert!(
        matches!(
            compare_outcomes(
                &expected_int,
                &expected_int,
                &expected_int,
                &explicit_null_optional
            ),
            VectorOutcome::Fail { .. }
        ),
        "comparator must reject explicit null for absent optional field"
    );

    // Calibration 5: Matching outcomes must return Pass.
    let matching = compare_outcomes(
        &expected_default,
        &expected_default,
        &expected_default,
        &expected_default,
    );
    assert_eq!(matching, VectorOutcome::Pass);

    // Calibration 5: Report accounting preserves Pass, Fail, Unsupported, and Untested distinctly.
    let manifest = corpus_json("manifest.json");
    let mut report = DifferentialReport::new(&manifest);
    report.register_untested(
        VectorKey {
            group: "calibration",
            id: "vec-pass",
            category: VectorCategory::Argv,
            contract: "cal",
        },
        expected_default.clone(),
    );
    report.register_untested(
        VectorKey {
            group: "calibration",
            id: "vec-fail",
            category: VectorCategory::Argv,
            contract: "cal",
        },
        expected_diag.clone(),
    );
    report.register_untested(
        VectorKey {
            group: "calibration",
            id: "vec-unsupported",
            category: VectorCategory::Argv,
            contract: "cal",
        },
        json!({}),
    );
    report.register_untested(
        VectorKey {
            group: "calibration",
            id: "vec-untested",
            category: VectorCategory::Argv,
            contract: "cal",
        },
        json!({}),
    );

    report.record_result(
        "calibration",
        "vec-pass",
        ObservedOutcomes {
            ts_bun: Some(expected_default.clone()),
            ts_node: Some(expected_default.clone()),
            rust: Some(expected_default),
        },
        VectorOutcome::Pass,
    );
    report.record_result(
        "calibration",
        "vec-fail",
        ObservedOutcomes {
            ts_bun: Some(expected_diag.clone()),
            ts_node: Some(expected_diag),
            rust: Some(rust_wrong_token_index),
        },
        diag_outcome,
    );
    report.record_result(
        "calibration",
        "vec-unsupported",
        ObservedOutcomes {
            ts_bun: None,
            ts_node: None,
            rust: None,
        },
        VectorOutcome::Unsupported {
            reason: "injected unsupported test".to_owned(),
        },
    );
    report.finalize();

    assert_eq!(report.summary.total, 4);
    assert_eq!(report.summary.pass, 1);
    assert_eq!(report.summary.fail, 1);
    assert_eq!(report.summary.unsupported, 1);
    assert_eq!(report.summary.untested, 1);
}

#[test]
fn typescript_and_rust_achieve_full_differential_parity_across_corpus_cli_v1() {
    let manifest = corpus_json("manifest.json");
    let mut report = DifferentialReport::new(&manifest);

    // Load usage docs first so help argv vectors can also verify semantic usage facts.
    let usage_files = manifest
        .get("usageFacts")
        .and_then(Value::as_array)
        .expect("manifest.usageFacts");
    let mut usage_nodes_by_contract: BTreeMap<String, (String, Vec<Value>)> = BTreeMap::new();
    let mut usage_nodes_by_id: BTreeMap<(String, String), Value> = BTreeMap::new();
    for file_val in usage_files {
        let rel = file_val.as_str().expect("usage file path");
        let doc = corpus_json(rel);
        let contract = doc
            .get("contract")
            .and_then(Value::as_str)
            .expect("usage.contract")
            .to_owned();
        let nodes = doc
            .get("nodes")
            .and_then(Value::as_array)
            .expect("usage.nodes")
            .clone();
        for node in &nodes {
            let id = node.get("id").and_then(Value::as_str).expect("node id");
            let expected = json!({
                "usageFacts": expected_usage_facts_for_node(node),
                "fallbacks": {
                    "empty": true,
                    "unknown": true,
                    "hostile": true,
                }
            });
            report.register_untested(
                VectorKey {
                    group: rel,
                    id: if id.is_empty() { "<root>" } else { id },
                    category: VectorCategory::Usage,
                    contract: &contract,
                },
                expected,
            );
            usage_nodes_by_id.insert((contract.clone(), id.to_owned()), node.clone());
        }
        usage_nodes_by_contract.insert(contract, (rel.to_owned(), nodes));
    }

    // Register all argv vectors from manifest.
    let argv_files = manifest
        .get("argvVectors")
        .and_then(Value::as_array)
        .expect("manifest.argvVectors");
    let mut argv_groups: Vec<(String, String, Vec<Value>)> = Vec::new();
    for file_val in argv_files {
        let rel = file_val.as_str().expect("argv file path");
        let doc = corpus_json(rel);
        let contract = doc
            .get("contract")
            .and_then(Value::as_str)
            .expect("argv.contract")
            .to_owned();
        let cases = doc
            .get("cases")
            .and_then(Value::as_array)
            .expect("argv.cases")
            .clone();
        for case in &cases {
            let id = case.get("id").and_then(Value::as_str).expect("case id");
            let expected = expected_normalized_argv_outcome(
                &contract,
                case.get("outcome").expect("case outcome"),
                &usage_nodes_by_id,
            );
            report.register_untested(
                VectorKey {
                    group: rel,
                    id,
                    category: VectorCategory::Argv,
                    contract: &contract,
                },
                expected,
            );
        }
        argv_groups.push((rel.to_owned(), contract, cases));
    }

    // Register all payload vectors from manifest.
    let payload_files = manifest
        .get("payloadVectors")
        .and_then(Value::as_array)
        .expect("manifest.payloadVectors");
    let mut payload_groups: BTreeMap<String, (String, Vec<Value>)> = BTreeMap::new();
    for file_val in payload_files {
        let rel = file_val.as_str().expect("payload file path");
        let doc = corpus_json(rel);
        let contract = doc
            .get("contract")
            .and_then(Value::as_str)
            .expect("payload.contract")
            .to_owned();
        let cases = doc
            .get("cases")
            .and_then(Value::as_array)
            .expect("payload.cases")
            .clone();
        for case in &cases {
            let id = case.get("id").and_then(Value::as_str).expect("case id");
            let target = case.get("target").and_then(Value::as_str).expect("target");
            let valid = case.get("valid").and_then(Value::as_bool).expect("valid");
            report.register_untested(
                VectorKey {
                    group: rel,
                    id,
                    category: VectorCategory::Payload,
                    contract: &contract,
                },
                json!({
                    "target": target,
                    "valid": valid,
                }),
            );
        }
        payload_groups.insert(contract, (rel.to_owned(), cases));
    }

    assert_eq!(
        report.vectors.len(),
        97,
        "manifest must register all 97 corpus/cli-v1 vectors (40 qw-argv + 10 numeric-and-list-argv + 17 gh-wait-argv + 4 qw-usage + 3 gh-wait-usage + 13 qw-payloads + 10 gh-wait-payloads)"
    );

    // Execute each contract once per emitter (Bun, Node, Rust).
    for (argv_rel, contract, cases) in &argv_groups {
        let canon = corpus_canon(contract);
        let empty_usage: Vec<Value> = Vec::new();
        let (usage_rel, usage_nodes) = match usage_nodes_by_contract.get(contract) {
            Some((rel, nodes)) => (Some(rel.as_str()), nodes.as_slice()),
            None => (None, empty_usage.as_slice()),
        };

        let args_serializer = match contract.as_str() {
            "canon/positive/qw.canon.json" => rust_qw_args_serializer(),
            "canon/positive/numeric-and-list.canon.json" => rust_numeric_args_serializer(),
            "canon/positive/gh-wait.canon.json" => rust_gh_wait_args_serializer(),
            other => panic!("unsupported corpus contract in differential harness: {other}"),
        };

        let run_input = ContractRunInput {
            contract,
            canon: &canon,
            argv_cases: cases,
            usage_nodes,
            usage_nodes_by_id: &usage_nodes_by_id,
        };
        let ts_bun = run_ts_contract(&run_input, "bun");
        let ts_node = run_ts_contract(&run_input, "node");
        let rust = run_rust_contract(&run_input, args_serializer);

        // Exact JSON equality of commandArgSchemas, invocationSchema, and resultSchemas.
        assert_schemas_identical(contract, &ts_bun.schemas, &ts_node.schemas, &rust.schemas);

        // Compare all argv vectors for this contract.
        for case in cases {
            let id = case.get("id").and_then(Value::as_str).expect("case id");
            let expected = expected_normalized_argv_outcome(
                contract,
                case.get("outcome").expect("case outcome"),
                &usage_nodes_by_id,
            );
            let bun_val = ts_bun.argv_outcomes.get(id).cloned();
            let node_val = ts_node.argv_outcomes.get(id).cloned();
            let rust_val = rust.argv_outcomes.get(id).cloned();

            let outcome = match (&bun_val, &node_val, &rust_val) {
                (Some(b), Some(n), Some(r)) => compare_outcomes(&expected, b, n, r),
                _ => VectorOutcome::Untested {
                    reason: format!(
                        "missing execution output for `{id}` (bun={}, node={}, rust={})",
                        bun_val.is_some(),
                        node_val.is_some(),
                        rust_val.is_some()
                    ),
                },
            };
            report.record_result(
                argv_rel,
                id,
                ObservedOutcomes {
                    ts_bun: bun_val,
                    ts_node: node_val,
                    rust: rust_val,
                },
                outcome,
            );
        }

        // Compare all usage node vectors for this contract.
        if let Some(u_rel) = usage_rel {
            for node in usage_nodes {
                let raw_id = node.get("id").and_then(Value::as_str).expect("node id");
                let report_id = if raw_id.is_empty() { "<root>" } else { raw_id };
                let expected = json!({
                    "usageFacts": expected_usage_facts_for_node(node),
                    "fallbacks": {
                        "empty": true,
                        "unknown": true,
                        "hostile": true,
                    }
                });
                let build_usage_val = |exec: &ContractExecution| {
                    exec.usage_texts.get(raw_id).map(|text| {
                        json!({
                            "usageFacts": normalize_usage_facts(node, text, true),
                            "fallbacks": {
                                "empty": exec.usage_fallbacks.get("empty").copied().unwrap_or(false),
                                "unknown": exec.usage_fallbacks.get("unknown").copied().unwrap_or(false),
                                "hostile": exec.usage_fallbacks.get("hostile").copied().unwrap_or(false),
                            }
                        })
                    })
                };
                let bun_val = build_usage_val(&ts_bun);
                let node_val = build_usage_val(&ts_node);
                let rust_val = build_usage_val(&rust);
                let outcome = match (&bun_val, &node_val, &rust_val) {
                    (Some(b), Some(n), Some(r)) => compare_outcomes(&expected, b, n, r),
                    _ => VectorOutcome::Untested {
                        reason: format!("missing usage text for node `{report_id}`"),
                    },
                };
                report.record_result(
                    u_rel,
                    report_id,
                    ObservedOutcomes {
                        ts_bun: bun_val,
                        ts_node: node_val,
                        rust: rust_val,
                    },
                    outcome,
                );
            }
        }

        // Compare all payload schema vectors for this contract.
        if let Some((p_rel, payload_cases)) = payload_groups.get(contract) {
            for case in payload_cases {
                let id = case.get("id").and_then(Value::as_str).expect("case id");
                let target = case.get("target").and_then(Value::as_str).expect("target");
                let valid = case.get("valid").and_then(Value::as_bool).expect("valid");
                let expected = json!({
                    "target": target,
                    "valid": valid,
                });
                let bun_val = validate_payload_case(&ts_bun.schemas, case);
                let node_val = validate_payload_case(&ts_node.schemas, case);
                let rust_val = validate_payload_case(&rust.schemas, case);
                let outcome = compare_outcomes(&expected, &bun_val, &node_val, &rust_val);
                report.record_result(
                    p_rel,
                    id,
                    ObservedOutcomes {
                        ts_bun: Some(bun_val),
                        ts_node: Some(node_val),
                        rust: Some(rust_val),
                    },
                    outcome,
                );
            }
        }
    }

    report.finalize();
    let report_json =
        serde_json::to_string_pretty(&report).expect("DifferentialReport must serialize to JSON");
    assert!(
        !report_json.is_empty(),
        "serialized DifferentialReport must be non-empty"
    );

    assert_eq!(report.summary.total, 97, "expected 97 total corpus vectors");
    assert_eq!(
        report.summary.fail, 0,
        "expected 0 differential failures:\n{report_json}"
    );
    assert_eq!(
        report.summary.unsupported, 0,
        "expected 0 unsupported vectors:\n{report_json}"
    );
    assert_eq!(
        report.summary.untested, 0,
        "expected 0 untested vectors:\n{report_json}"
    );
    assert_eq!(
        report.summary.pass, 97,
        "expected all 97 corpus vectors to pass:\n{report_json}"
    );
}
