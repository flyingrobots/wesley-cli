//! Unified `corpus/cli-v1` conformance runner for standalone `wesley-cli-rust` output.
//!
//! Emits standalone Rust modules via `wesley_cli_rust::emit(&canon, Target::Standalone)`,
//! compiles each contract once with `rustc --edition=2024 -Dwarnings` (`std`-only), and
//! verifies all 67 argv vectors, 7 usage nodes, 23 payload cases, and canon-reordering
//! determinism against `corpus/cli-v1`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly"
)]

use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::tempdir;
use wesley_cli_canon::{CanonV1, decode_strict_json, fingerprint_v1};
use wesley_cli_rust::{Target, emit};

struct ExtractedResultSchema {
    id: String,
    version: String,
    schema: Value,
}

struct CompiledOutput {
    executed_argv: usize,
    executed_usage: usize,
    invocation_schema: Option<Value>,
    command_schemas: BTreeMap<String, Value>,
    result_schemas: Vec<ExtractedResultSchema>,
}

#[derive(Default)]
struct VectorCounts {
    invocation: usize,
    control: usize,
    diagnostic: usize,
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

fn format_argv_expr(case: &Value) -> String {
    let argv = case
        .get("argv")
        .and_then(Value::as_array)
        .expect("argv array");
    let rendered: Vec<String> = argv
        .iter()
        .map(|v| format!("{:?}", v.as_str().expect("argv str")))
        .collect();
    format!("s(&[{}])", rendered.join(", "))
}

fn format_opt_str(args: &Value, key: &str) -> String {
    match args.get(key).and_then(Value::as_str) {
        Some(v) => format!("Some(String::from({v:?}))"),
        None => "None".to_owned(),
    }
}

fn format_vec_str(items: &[Value]) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|v| format!("String::from({:?})", v.as_str().expect("string item")))
        .collect();
    format!("vec![{}]", rendered.join(", "))
}

fn expected_qw_invocation_expr(command: &str, args: &Value) -> String {
    match command {
        "install" => {
            let manifest_pos = format_opt_str(args, "manifestPos");
            let allow_dirty = args
                .get("allowDirty")
                .and_then(Value::as_bool)
                .expect("allowDirty");
            let lock = format_opt_str(args, "lock");
            let manifest_flag = format_opt_str(args, "manifestFlag");
            let quiet = args.get("quiet").and_then(Value::as_bool).expect("quiet");
            let root = format_opt_str(args, "root");
            let skip_sync = args
                .get("skipSync")
                .and_then(Value::as_bool)
                .expect("skipSync");
            format!(
                "CliAction::Command(CliArgs::Install(InstallArgs {{ \
                 manifest_pos: {manifest_pos}, allow_dirty: {allow_dirty}, lock: {lock}, \
                 manifest_flag: {manifest_flag}, quiet: {quiet}, root: {root}, \
                 skip_sync: {skip_sync} }}))"
            )
        }
        "warpspace.verify" => {
            let roots = format_vec_str(args.get("roots").and_then(Value::as_array).expect("roots"));
            let mode = match args.get("mode").and_then(Value::as_str).expect("mode") {
                "FAST" => "VerifyMode::Fast",
                "FULL" => "VerifyMode::Full",
                other => panic!("unexpected VerifyMode: {other}"),
            };
            format!(
                "CliAction::Command(CliArgs::WarpspaceVerify(VerifyArgs {{ \
                 roots: {roots}, mode: {mode} }}))"
            )
        }
        other => panic!("unexpected qw invocation command: {other}"),
    }
}

fn expected_numeric_invocation_expr(command: &str, args: &Value) -> String {
    assert_eq!(command, "calc", "unexpected numeric-and-list command");
    let value = args.get("value").and_then(Value::as_i64).expect("value");
    let max = args.get("max").and_then(Value::as_i64).expect("max");
    let min = args.get("min").and_then(Value::as_i64).expect("min");
    let extra = match args.get("extra").and_then(Value::as_array) {
        Some(arr) => format!("Some({})", format_vec_str(arr)),
        None => "None".to_owned(),
    };
    let tags = match args.get("tags").and_then(Value::as_array) {
        Some(arr) => format!("Some({})", format_vec_str(arr)),
        None => "None".to_owned(),
    };
    format!(
        "CliAction::Command(CliArgs::Calc(CalcArgs {{ \
         value: {value}, extra: {extra}, max: {max}, min: {min}, tags: {tags} }}))"
    )
}

fn expected_gh_wait_invocation_expr(command: &str, args: &Value) -> String {
    let url = args.get("url").and_then(Value::as_str).expect("url");
    let head = args.get("head").and_then(Value::as_str).expect("head");
    let timeout = args
        .get("timeout")
        .and_then(Value::as_i64)
        .expect("timeout");
    match command {
        "checks" => format!(
            "CliAction::Command(CliArgs::Checks(ChecksArgs {{ \
             url: String::from({url:?}), head: String::from({head:?}), timeout: {timeout} }}))"
        ),
        "review" => {
            let by = args.get("by").and_then(Value::as_str).expect("by");
            format!(
                "CliAction::Command(CliArgs::Review(ReviewArgs {{ \
                 url: String::from({url:?}), by: String::from({by:?}), head: String::from({head:?}), timeout: {timeout} }}))"
            )
        }
        other => panic!("unexpected gh-wait invocation command: {other}"),
    }
}

fn expected_control_expr(outcome: &Value) -> String {
    let action = outcome
        .get("action")
        .and_then(Value::as_str)
        .expect("control action");
    match action {
        "help" => {
            let node = outcome.get("node").and_then(Value::as_str).expect("node");
            let expected_cmd = if node.is_empty() {
                "None".to_owned()
            } else {
                format!("Some({node:?})")
            };
            format!(
                "CliAction::Help {{ command: {expected_cmd}, text: render_usage({expected_cmd}) }}"
            )
        }
        "version" => {
            let version = outcome
                .get("version")
                .and_then(Value::as_str)
                .expect("version");
            format!("CliAction::Version {{ version: {version:?} }}")
        }
        other => panic!("unexpected control action: {other}"),
    }
}

fn expected_diagnostic_expr(outcome: &Value) -> (&str, String) {
    let code = outcome
        .get("code")
        .and_then(Value::as_str)
        .expect("diagnostic code");
    let str_field = |k: &str| outcome.get(k).and_then(Value::as_str).expect(k);
    let u64_field = |k: &str| outcome.get(k).and_then(Value::as_u64).expect(k);

    let expr = match code {
        "cli.invalid_token" => {
            format!(
                "CliDiagnostic::InvalidToken {{ token_index: {} }}",
                u64_field("tokenIndex")
            )
        }
        "cli.missing_command" => {
            format!(
                "CliDiagnostic::MissingCommand {{ command_prefix: {:?} }}",
                str_field("commandPrefix")
            )
        }
        "cli.unknown_command" => format!(
            "CliDiagnostic::UnknownCommand {{ command_prefix: {:?}, token_index: {} }}",
            str_field("commandPrefix"),
            u64_field("tokenIndex")
        ),
        "cli.unexpected_control" => {
            let cmd = outcome
                .get("command")
                .and_then(Value::as_str)
                .map_or_else(|| "None".to_owned(), |c| format!("Some({c:?})"));
            let prefix = outcome
                .get("commandPrefix")
                .and_then(Value::as_str)
                .map_or_else(|| "None".to_owned(), |p| format!("Some({p:?})"));
            format!(
                "CliDiagnostic::UnexpectedControl {{ command: {cmd}, command_prefix: {prefix}, token_index: {} }}",
                u64_field("tokenIndex")
            )
        }
        "cli.unknown_option" => format!(
            "CliDiagnostic::UnknownOption {{ command: {:?}, token_index: {} }}",
            str_field("command"),
            u64_field("tokenIndex")
        ),
        "cli.duplicate_option" => format!(
            "CliDiagnostic::DuplicateOption {{ command: {:?}, field: {:?}, token_index: {}, first_token_index: {} }}",
            str_field("command"),
            str_field("field"),
            u64_field("tokenIndex"),
            u64_field("firstTokenIndex")
        ),
        "cli.missing_value" => format!(
            "CliDiagnostic::MissingValue {{ command: {:?}, field: {:?}, token_index: {} }}",
            str_field("command"),
            str_field("field"),
            u64_field("tokenIndex")
        ),
        "cli.unexpected_value" => format!(
            "CliDiagnostic::UnexpectedValue {{ command: {:?}, field: {:?}, token_index: {} }}",
            str_field("command"),
            str_field("field"),
            u64_field("tokenIndex")
        ),
        "cli.invalid_type" => format!(
            "CliDiagnostic::InvalidType {{ command: {:?}, field: {:?}, token_index: {}, expected_type: {:?} }}",
            str_field("command"),
            str_field("field"),
            u64_field("tokenIndex"),
            str_field("expectedType")
        ),
        "cli.unexpected_positional" => format!(
            "CliDiagnostic::UnexpectedPositional {{ command: {:?}, token_index: {} }}",
            str_field("command"),
            u64_field("tokenIndex")
        ),
        "cli.mutually_exclusive" => {
            let fields: Vec<String> = outcome
                .get("fields")
                .and_then(Value::as_array)
                .expect("fields")
                .iter()
                .map(|v| format!("{:?}", v.as_str().expect("field str")))
                .collect();
            format!(
                "CliDiagnostic::MutuallyExclusive {{ command: {:?}, group: {:?}, fields: vec![{}], token_index: {} }}",
                str_field("command"),
                str_field("group"),
                fields.join(", "),
                u64_field("tokenIndex")
            )
        }
        "cli.missing_required" => format!(
            "CliDiagnostic::MissingRequired {{ command: {:?}, field: {:?} }}",
            str_field("command"),
            str_field("field")
        ),
        other => panic!("unexpected diagnostic code in corpus: {other}"),
    };
    (code, expr)
}

fn append_diagnostic_case(body: &mut String, id: &str, case: &Value, outcome: &Value) {
    let (code, diag_expr) = expected_diagnostic_expr(outcome);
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
                body,
                "    {{\n\
                 \x20       let argv = s(&[{}]);\n\
                 \x20       let err = parse(&argv).expect_err(\"case {id}\");\n\
                 \x20       assert_eq!(err.diagnostic, {diag_expr}, \"case {id} diagnostic\");\n\
                 \x20       assert_eq!(err.diagnostic.code(), {code:?}, \"case {id} code\");\n\
                 \x20       assert!(!err.message.contains('\\0'), \"case {id} NUL leak in message\");\n\
                 \x20       assert!(!err.usage.contains('\\0'), \"case {id} NUL leak in usage\");\n\
                 \x20       let os_argv: Vec<std::ffi::OsString> = argv.iter().map(std::ffi::OsString::from).collect();\n\
                 \x20       let os_err = parse_cli_os(&os_argv).expect_err(\"case {id} os\");\n\
                 \x20       assert_eq!(os_err.diagnostic, {diag_expr}, \"case {id} os diagnostic\");\n\
                 \x20       executed_argv += 1;\n\
                 \x20   }}",
                rendered.join(", ")
            );
        } else {
            let rendered_vecs: Vec<String> = byte_vecs
                .iter()
                .map(|b| format!("std::ffi::OsString::from_vec(vec!{b:?})"))
                .collect();
            let _ = writeln!(
                body,
                "    #[cfg(unix)]\n\
                 \x20   {{\n\
                 \x20       use std::os::unix::ffi::OsStringExt;\n\
                 \x20       let os_argv = vec![{}];\n\
                 \x20       let err = parse_cli_os(&os_argv).expect_err(\"case {id}\");\n\
                 \x20       assert_eq!(err.diagnostic, {diag_expr}, \"case {id} diagnostic\");\n\
                 \x20       assert_eq!(err.diagnostic.code(), {code:?}, \"case {id} code\");\n\
                 \x20       executed_argv += 1;\n\
                 \x20   }}",
                rendered_vecs.join(", ")
            );
        }
        return;
    }

    let argv_expr = format_argv_expr(case);
    let _ = writeln!(
        body,
        "    {{\n\
         \x20       let err = parse(&{argv_expr}).expect_err(\"case {id}\");\n\
         \x20       assert_eq!(err.diagnostic, {diag_expr}, \"case {id} diagnostic\");\n\
         \x20       assert_eq!(err.diagnostic.code(), {code:?}, \"case {id} code\");\n\
         \x20       executed_argv += 1;\n\
         \x20   }}"
    );
}

fn append_argv_checks(
    body: &mut String,
    cases: &[Value],
    format_invocation: fn(&str, &Value) -> String,
) -> VectorCounts {
    let mut counts = VectorCounts::default();
    for case in cases {
        let id = case.get("id").and_then(Value::as_str).expect("case id");
        let outcome = case.get("outcome").expect("case outcome");
        let kind = outcome
            .get("kind")
            .and_then(Value::as_str)
            .expect("outcome kind");
        match kind {
            "invocation" => {
                counts.invocation += 1;
                let argv_expr = format_argv_expr(case);
                let command = outcome
                    .get("command")
                    .and_then(Value::as_str)
                    .expect("command");
                let args = outcome.get("args").expect("args");
                let expected = format_invocation(command, args);
                let _ = writeln!(
                    body,
                    "    assert_eq!(parse(&{argv_expr}), Ok({expected}), \"case {id}\");\n\
                     \x20   executed_argv += 1;"
                );
            }
            "control" => {
                counts.control += 1;
                let argv_expr = format_argv_expr(case);
                let expected = expected_control_expr(outcome);
                let _ = writeln!(
                    body,
                    "    assert_eq!(parse(&{argv_expr}), Ok({expected}), \"case {id}\");\n\
                     \x20   executed_argv += 1;"
                );
            }
            "diagnostic" => {
                counts.diagnostic += 1;
                append_diagnostic_case(body, id, case, outcome);
            }
            other => panic!("unexpected outcome kind in corpus: {other}"),
        }
    }
    counts
}

fn append_usage_checks(body: &mut String, nodes: &[Value]) -> usize {
    body.push_str(
        "    let root_usage = render_usage(None);\n\
         \x20   assert!(!root_usage.is_empty(), \"root usage must not be empty\");\n\
         \x20   assert_eq!(render_usage(Some(\"\")), root_usage, \"empty id must map to root\");\n\
         \x20   assert_eq!(render_usage(Some(\"unknown\")), root_usage, \"unknown id must fall back to root\");\n\
         \x20   assert_eq!(render_usage(Some(\"__proto__\")), root_usage, \"hostile id must fall back to root\");\n",
    );

    for node in nodes {
        let id = node.get("id").and_then(Value::as_str).expect("node id");
        let intent = node
            .get("intent")
            .and_then(Value::as_str)
            .expect("node intent");
        let arg = if id.is_empty() {
            "None".to_owned()
        } else {
            format!("Some({id:?})")
        };
        let _ = writeln!(
            body,
            "    {{\n\
             \x20       let text = render_usage({arg});\n\
             \x20       assert!(!text.is_empty(), \"usage for '{id}' must not be empty\");\n\
             \x20       assert!(!text.contains('\\r'), \"usage for '{id}' must use LF only\");\n\
             \x20       assert!(!text.contains('\\x1b'), \"usage for '{id}' must not contain ANSI\");\n\
             \x20       assert!(text.contains({intent:?}), \"usage for '{id}' must include intent\");"
        );
        if let Some(desc) = node.get("description").and_then(Value::as_str) {
            let _ = writeln!(
                body,
                "        assert!(text.contains({desc:?}), \"usage for '{id}' must include description\");"
            );
        }
        for sub in node
            .get("subcommands")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let s = sub.as_str().expect("subcommand");
            let _ = writeln!(
                body,
                "        assert!(text.contains({s:?}), \"usage for '{id}' must include subcommand {s}\");"
            );
        }
        for pos in node
            .get("positionals")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = pos
                .get("name")
                .and_then(Value::as_str)
                .expect("positional name");
            let _ = writeln!(
                body,
                "        assert!(text.contains({name:?}), \"usage for '{id}' must include positional {name}\");"
            );
        }
        for flag in node
            .get("flags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let long = flag.get("long").and_then(Value::as_str).expect("flag long");
            let _ = writeln!(
                body,
                "        assert!(text.contains({long:?}), \"usage for '{id}' must include flag {long}\");"
            );
            if let Some(short) = flag.get("short").and_then(Value::as_str) {
                let _ = writeln!(
                    body,
                    "        assert!(text.contains({short:?}), \"usage for '{id}' must include short {short}\");"
                );
            }
        }
        for grp in node
            .get("exclusiveGroups")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let gname = grp.get("group").and_then(Value::as_str).expect("group");
            let _ = writeln!(
                body,
                "        assert!(text.contains({gname:?}), \"usage for '{id}' must include exclusive group {gname}\");"
            );
            for member in grp
                .get("members")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let m = member.as_str().expect("member");
                let _ = writeln!(
                    body,
                    "        assert!(text.contains({m:?}), \"usage for '{id}' must include group member {m}\");"
                );
            }
        }
        body.push_str("        executed_usage += 1;\n    }\n");
    }
    nodes.len()
}

fn compile_once_and_run(generated_source: &str, driver_main: &str) -> CompiledOutput {
    let dir = tempdir().expect("temp dir");
    let gen_path = dir.path().join("generated.rs");
    let main_path = dir.path().join("main.rs");
    let bin_path = dir.path().join("conformance_driver");

    fs::write(&gen_path, generated_source).expect("write generated standalone rust");
    fs::write(&main_path, format!("mod generated;\n{driver_main}")).expect("write driver");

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
        .expect("run conformance driver");
    assert!(
        run.status.success(),
        "conformance driver failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );

    parse_driver_stdout(&String::from_utf8(run.stdout).expect("UTF-8 driver stdout"))
}

fn parse_driver_stdout(stdout: &str) -> CompiledOutput {
    let mut executed_argv = 0usize;
    let mut executed_usage = 0usize;
    let mut invocation_schema = None;
    let mut command_schemas = BTreeMap::new();
    let mut result_schemas = Vec::new();

    for line in stdout.lines() {
        let mut parts = line.splitn(2, '\t');
        let tag = parts.next().expect("tag");
        let rest = parts.next().expect("payload");
        match tag {
            "WITNESS_ARGV" => executed_argv = rest.parse().expect("argv witness count"),
            "WITNESS_USAGE" => executed_usage = rest.parse().expect("usage witness count"),
            "SCHEMA_INVOCATION" => {
                invocation_schema = Some(serde_json::from_str(rest).expect("invocation JSON"));
            }
            "SCHEMA_COMMAND" => {
                let (cmd_id, json) = rest.split_once('\t').expect("command schema line");
                let schema: Value = serde_json::from_str(json).expect("command schema JSON");
                command_schemas.insert(cmd_id.to_owned(), schema);
            }
            "SCHEMA_RESULT" => {
                let mut fields = rest.splitn(3, '\t');
                let id = fields.next().expect("result id").to_owned();
                let version = fields.next().expect("result version").to_owned();
                let schema: Value =
                    serde_json::from_str(fields.next().expect("result JSON")).expect("result JSON");
                result_schemas.push(ExtractedResultSchema {
                    id,
                    version,
                    schema,
                });
            }
            other => panic!("unexpected driver output tag: {other}"),
        }
    }

    CompiledOutput {
        executed_argv,
        executed_usage,
        invocation_schema,
        command_schemas,
        result_schemas,
    }
}

fn validate_payload_corpus(
    output: &CompiledOutput,
    rel_path: &str,
    expected_total: usize,
    expected_canon: usize,
    expected_schema: usize,
) {
    let payloads_doc = corpus_json(rel_path);
    let cases = payloads_doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("payload cases");
    assert_eq!(
        cases.len(),
        expected_total,
        "expected {expected_total} payload cases in {rel_path}"
    );

    let invocation_schema = output
        .invocation_schema
        .as_ref()
        .expect("invocation schema must be emitted");
    let invocation_validator = jsonschema::draft202012::new(invocation_schema)
        .expect("invocation schema must compile under Draft 2020-12");

    let mut canon_checked = 0usize;
    let mut schema_checked = 0usize;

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

        let actual_valid = if target == "canon" {
            canon_checked += 1;
            let raw = serde_json::to_string(payload).expect("serialize canon payload");
            decode_strict_json(&raw).is_ok()
        } else if target == "invocation" {
            schema_checked += 1;
            invocation_validator.is_valid(payload)
        } else if let Some(cmd_id) = target.strip_prefix("args:") {
            schema_checked += 1;
            let schema = output
                .command_schemas
                .get(cmd_id)
                .unwrap_or_else(|| panic!("case `{id}`: missing arg schema for `{cmd_id}`"));
            let validator = jsonschema::draft202012::new(schema)
                .unwrap_or_else(|e| panic!("case `{id}`: invalid arg schema for `{cmd_id}`: {e}"));
            validator.is_valid(payload)
        } else if let Some(res_ref) = target.strip_prefix("result:") {
            schema_checked += 1;
            let (res_id, res_ver) = res_ref
                .split_once('@')
                .unwrap_or_else(|| panic!("case `{id}`: malformed result target `{target}`"));
            let entry = output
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

        assert_eq!(
            actual_valid, expected_valid,
            "payload case `{id}` ({target}): expected valid={expected_valid}, got {actual_valid}"
        );
    }

    assert_eq!(
        canon_checked, expected_canon,
        "expected {expected_canon} canon payload cases in {rel_path}"
    );
    assert_eq!(
        schema_checked, expected_schema,
        "expected {expected_schema} schema payload cases in {rel_path}"
    );
    assert_eq!(canon_checked + schema_checked, expected_total);
}

#[test]
fn qw_standalone_passes_all_corpus_argv_usage_and_payload_vectors() {
    // Oracle: corpus/cli-v1/argv/qw-argv.json (40), usage/qw-usage.json (4), payloads/qw-payloads.json (13).
    let canon = corpus_canon("canon/positive/qw.canon.json");
    let expected_fp = fingerprint_v1(&canon).expect("qw fingerprint");
    let generated_source = emit(&canon, Target::Standalone).expect("qw standalone should emit");

    let argv_doc = corpus_json("argv/qw-argv.json");
    let argv_cases = argv_doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("qw-argv.json cases");
    assert_eq!(argv_cases.len(), 40, "qw-argv.json must contain 40 vectors");

    let usage_doc = corpus_json("usage/qw-usage.json");
    let usage_nodes = usage_doc
        .get("nodes")
        .and_then(Value::as_array)
        .expect("qw-usage.json nodes");
    assert_eq!(usage_nodes.len(), 4, "qw-usage.json must contain 4 nodes");

    let mut driver = format!(
        "use generated::{{CliAction, CliArgs, CliDiagnostic, InstallArgs, VerifyArgs, VerifyMode, \
         parse, parse_cli_os, render_usage}};\n\
         fn s(items: &[&str]) -> Vec<String> {{ items.iter().map(|v| (*v).to_owned()).collect() }}\n\
         fn main() {{\n\
         \x20   assert_eq!(generated::FINGERPRINT, {expected_fp:?}, \"standalone fingerprint mismatch\");\n\
         \x20   let mut executed_argv: usize = 0;\n\
         \x20   let mut executed_usage: usize = 0;\n"
    );

    let counts = append_argv_checks(&mut driver, argv_cases, expected_qw_invocation_expr);
    assert_eq!(counts.invocation, 10, "expected 10 qw invocation vectors");
    assert_eq!(counts.control, 7, "expected 7 qw control vectors");
    assert_eq!(counts.diagnostic, 23, "expected 23 qw diagnostic vectors");

    let usage_count = append_usage_checks(&mut driver, usage_nodes);
    assert_eq!(usage_count, 4, "expected 4 qw usage nodes");

    driver.push_str(
        "    println!(\"SCHEMA_INVOCATION\\t{}\", generated::INVOCATION_SCHEMA_JSON);\n\
         \x20   for &(cmd_id, schema_json) in generated::COMMAND_ARG_SCHEMAS {\n\
         \x20       assert_eq!(generated::command_arg_schema(cmd_id), Some(schema_json));\n\
         \x20       println!(\"SCHEMA_COMMAND\\t{cmd_id}\\t{schema_json}\");\n\
         \x20   }\n\
         \x20   for entry in generated::RESULT_SCHEMAS {\n\
         \x20       assert_eq!(generated::result_schema(entry.id, entry.version), Some(entry));\n\
         \x20       println!(\"SCHEMA_RESULT\\t{}\\t{}\\t{}\", entry.id, entry.version, entry.schema_json);\n\
         \x20   }\n\
         \x20   println!(\"WITNESS_ARGV\\t{executed_argv}\");\n\
         \x20   println!(\"WITNESS_USAGE\\t{executed_usage}\");\n\
         }\n",
    );

    let output = compile_once_and_run(&generated_source, &driver);
    let expected_executed_argv = if cfg!(unix) { 40 } else { 39 };
    assert_eq!(
        output.executed_argv, expected_executed_argv,
        "all qw argv vectors must execute"
    );
    assert_eq!(
        output.executed_usage, 4,
        "all 4 qw usage nodes must execute"
    );

    validate_payload_corpus(&output, "payloads/qw-payloads.json", 13, 3, 10);
}

#[test]
fn gh_wait_standalone_passes_all_corpus_argv_usage_and_payload_vectors() {
    // Oracle: corpus/cli-v1/argv/gh-wait-argv.json (17), usage/gh-wait-usage.json (3), payloads/gh-wait-payloads.json (10).
    let canon = corpus_canon("canon/positive/gh-wait.canon.json");
    let expected_fp = fingerprint_v1(&canon).expect("gh-wait fingerprint");
    let generated_source =
        emit(&canon, Target::Standalone).expect("gh-wait standalone should emit");

    let argv_doc = corpus_json("argv/gh-wait-argv.json");
    let argv_cases = argv_doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("gh-wait-argv.json cases");
    assert_eq!(
        argv_cases.len(),
        17,
        "gh-wait-argv.json must contain 17 vectors"
    );

    let usage_doc = corpus_json("usage/gh-wait-usage.json");
    let usage_nodes = usage_doc
        .get("nodes")
        .and_then(Value::as_array)
        .expect("gh-wait-usage.json nodes");
    assert_eq!(
        usage_nodes.len(),
        3,
        "gh-wait-usage.json must contain 3 nodes"
    );

    let mut driver = format!(
        "use generated::{{ChecksArgs, CliAction, CliArgs, CliDiagnostic, ReviewArgs, \
         parse, render_usage}};\n\
         fn s(items: &[&str]) -> Vec<String> {{ items.iter().map(|v| (*v).to_owned()).collect() }}\n\
         fn main() {{\n\
         \x20   assert_eq!(generated::FINGERPRINT, {expected_fp:?}, \"standalone fingerprint mismatch\");\n\
         \x20   let mut executed_argv: usize = 0;\n\
         \x20   let mut executed_usage: usize = 0;\n"
    );

    let counts = append_argv_checks(&mut driver, argv_cases, expected_gh_wait_invocation_expr);
    assert_eq!(
        counts.invocation, 6,
        "expected 6 gh-wait invocation vectors"
    );
    assert_eq!(counts.control, 4, "expected 4 gh-wait control vectors");
    assert_eq!(
        counts.diagnostic, 7,
        "expected 7 gh-wait diagnostic vectors"
    );

    let usage_count = append_usage_checks(&mut driver, usage_nodes);
    assert_eq!(usage_count, 3, "expected 3 gh-wait usage nodes");

    driver.push_str(
        "    println!(\"SCHEMA_INVOCATION\\t{}\", generated::INVOCATION_SCHEMA_JSON);\n\
         \x20   for &(cmd_id, schema_json) in generated::COMMAND_ARG_SCHEMAS {\n\
         \x20       assert_eq!(generated::command_arg_schema(cmd_id), Some(schema_json));\n\
         \x20       println!(\"SCHEMA_COMMAND\\t{cmd_id}\\t{schema_json}\");\n\
         \x20   }\n\
         \x20   for entry in generated::RESULT_SCHEMAS {\n\
         \x20       assert_eq!(generated::result_schema(entry.id, entry.version), Some(entry));\n\
         \x20       println!(\"SCHEMA_RESULT\\t{}\\t{}\\t{}\", entry.id, entry.version, entry.schema_json);\n\
         \x20   }\n\
         \x20   println!(\"WITNESS_ARGV\\t{executed_argv}\");\n\
         \x20   println!(\"WITNESS_USAGE\\t{executed_usage}\");\n\
         }\n",
    );

    let output = compile_once_and_run(&generated_source, &driver);
    assert_eq!(
        output.executed_argv, 17,
        "all 17 gh-wait argv vectors must execute"
    );
    assert_eq!(
        output.executed_usage, 3,
        "all 3 gh-wait usage nodes must execute"
    );

    validate_payload_corpus(&output, "payloads/gh-wait-payloads.json", 10, 0, 10);
}

#[test]
fn numeric_and_list_standalone_passes_all_corpus_argv_vectors() {
    // Oracle: corpus/cli-v1/argv/numeric-and-list-argv.json (all 10 vectors).
    let canon = corpus_canon("canon/positive/numeric-and-list.canon.json");
    let expected_fp = fingerprint_v1(&canon).expect("numeric-and-list fingerprint");
    let generated_source =
        emit(&canon, Target::Standalone).expect("numeric-and-list standalone should emit");

    let argv_doc = corpus_json("argv/numeric-and-list-argv.json");
    let argv_cases = argv_doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("numeric-and-list-argv.json cases");
    assert_eq!(
        argv_cases.len(),
        10,
        "numeric-and-list-argv.json must contain 10 vectors"
    );

    let mut driver = format!(
        "use generated::{{CalcArgs, CliAction, CliArgs, CliDiagnostic, parse}};\n\
         fn s(items: &[&str]) -> Vec<String> {{ items.iter().map(|v| (*v).to_owned()).collect() }}\n\
         fn main() {{\n\
         \x20   assert_eq!(generated::FINGERPRINT, {expected_fp:?}, \"standalone fingerprint mismatch\");\n\
         \x20   let mut executed_argv: usize = 0;\n"
    );

    let counts = append_argv_checks(&mut driver, argv_cases, expected_numeric_invocation_expr);
    assert_eq!(
        counts.invocation, 3,
        "expected 3 numeric-and-list invocation vectors"
    );
    assert_eq!(
        counts.control, 0,
        "expected 0 numeric-and-list control vectors"
    );
    assert_eq!(
        counts.diagnostic, 7,
        "expected 7 numeric-and-list diagnostic vectors"
    );

    driver.push_str(
        "    println!(\"WITNESS_ARGV\\t{executed_argv}\");\n\
         }\n",
    );

    let output = compile_once_and_run(&generated_source, &driver);
    assert_eq!(
        output.executed_argv, 10,
        "all 10 numeric-and-list argv vectors must execute"
    );
}

#[test]
fn positive_canon_standalone_emission_is_deterministic_across_reordering() {
    // Oracle: corpus/cli-v1/manifest.json canonPositive (4/4 positive contracts).
    let manifest = corpus_json("manifest.json");
    let positives = manifest
        .get("canonPositive")
        .and_then(Value::as_array)
        .expect("manifest canonPositive");
    assert_eq!(
        positives.len(),
        4,
        "manifest.json must list 4 positive canon contracts"
    );

    let mut emitted_by_id = BTreeMap::new();
    for entry in positives {
        let id = entry.get("id").and_then(Value::as_str).expect("entry id");
        let path = entry
            .get("path")
            .and_then(Value::as_str)
            .expect("entry path");
        let expected_sha = entry
            .get("expectedSha256")
            .and_then(Value::as_str)
            .expect("expectedSha256");

        let canon = corpus_canon(path);
        let actual_sha = fingerprint_v1(&canon).expect("fingerprint");
        assert_eq!(
            actual_sha, expected_sha,
            "positive canon `{id}` SHA-256 mismatch"
        );

        let src = emit(&canon, Target::Standalone)
            .unwrap_or_else(|e| panic!("positive canon `{id}` standalone emit failed: {e}"));
        assert!(
            src.contains(expected_sha),
            "standalone output for `{id}` must embed expected fingerprint"
        );
        emitted_by_id.insert(id.to_owned(), src);
    }

    assert_eq!(emitted_by_id.len(), 4, "all 4 positive canons must emit");
    assert_eq!(
        emitted_by_id.get("qw"),
        emitted_by_id.get("qw-reordered"),
        "standalone Rust output must be byte-identical across qw.canon.json and qw-reordered.canon.json"
    );
}
