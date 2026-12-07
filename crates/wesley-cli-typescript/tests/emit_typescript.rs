//! RED -> GREEN behavioral and conformance tests for `wesley-cli-typescript` (RFC 0001 §4 & §6).

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_typescript::{TypeScriptBundle, emit_typescript};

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

fn load_json(rel_path: &str) -> Value {
    let path = repo_root().join("corpus/cli-v1").join(rel_path);
    let raw = fs::read_to_string(&path).expect("read json fixture");
    serde_json::from_str(&raw).expect("parse json fixture")
}

fn write_bundle(dir: &Path, bundle: &TypeScriptBundle) {
    fs::write(dir.join("cli.types.ts"), &bundle.types_ts).expect("write cli.types.ts");
    fs::write(dir.join("cli.parser.ts"), &bundle.parser_ts).expect("write cli.parser.ts");
    fs::write(dir.join("cli.schemas.ts"), &bundle.schemas_ts).expect("write cli.schemas.ts");
}

fn run_js_harness(dir: &Path, script_name: &str, script_body: &str) {
    let script_path = dir.join(script_name);
    fs::write(&script_path, script_body).expect("write test harness script");

    for runtime in ["bun", "node"] {
        let output = Command::new(runtime)
            .arg(&script_path)
            .current_dir(dir)
            .output()
            .unwrap_or_else(|err| panic!("failed to spawn {runtime}: {err}"));
        assert!(
            output.status.success(),
            "{runtime} harness failed (status={:?}):\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn build_argv_harness_script(vectors: &Value, expected_version: &str) -> String {
    let cases_json =
        serde_json::to_string(vectors.get("cases").expect("cases array")).expect("serialize cases");
    let version_json = serde_json::to_string(expected_version).expect("serialize version");
    format!(
        r#"import assert from "node:assert/strict";
import {{ parseCli, renderUsage }} from "./cli.parser.ts";
import {{ commandArgSchemas, invocationSchema }} from "./cli.schemas.ts";

const cases = {cases_json};
const expectedVersion = {version_json};

assert.equal(typeof commandArgSchemas, "object");
assert.equal(typeof invocationSchema, "object");

for (const c of cases) {{
  let argv;
  if (Array.isArray(c.argvHexTokens) && c.argvHexTokens.length > 0) {{
    argv = c.argvHexTokens.map((hex) => {{
      if (hex === "00") return "a\0b";
      if (hex === "ff") return "\uD800";
      return Buffer.from(hex, "hex").toString("utf8");
    }});
  }} else {{
    argv = c.argv;
  }}

  const res = parseCli(argv);
  const expected = c.outcome;

  if (expected.kind === "invocation") {{
    assert.equal(res.ok, true, `case ${{c.id}} expected ok=true, got ${{JSON.stringify(res)}}`);
    assert.equal(res.value.kind, "command", `case ${{c.id}} expected kind=command`);
    assert.equal(res.value.invocation.command, expected.command, `case ${{c.id}} command mismatch`);
    assert.deepStrictEqual(res.value.invocation.args, expected.args, `case ${{c.id}} args mismatch`);
  }} else if (expected.kind === "control") {{
    assert.equal(res.ok, true, `case ${{c.id}} expected ok=true, got ${{JSON.stringify(res)}}`);
    if (expected.action === "help") {{
      assert.equal(res.value.kind, "help", `case ${{c.id}} expected kind=help`);
      const expectedCmd = expected.node === "" ? null : expected.node;
      assert.equal(res.value.command, expectedCmd, `case ${{c.id}} help command mismatch`);
      assert.equal(typeof res.value.text, "string");
      assert.ok(res.value.text.length > 0);
      assert.equal(res.value.text, renderUsage(expected.node === "" ? undefined : expected.node));
    }} else if (expected.action === "version") {{
      assert.equal(res.value.kind, "version", `case ${{c.id}} expected kind=version`);
      assert.equal(res.value.version, expected.version ?? expectedVersion);
    }} else {{
      assert.fail(`unknown control action ${{expected.action}}`);
    }}
  }} else if (expected.kind === "diagnostic") {{
    assert.equal(res.ok, false, `case ${{c.id}} expected ok=false, got ${{JSON.stringify(res)}}`);
    const diag = res.error.diagnostic;
    assert.equal(diag.code, expected.code, `case ${{c.id}} diagnostic code mismatch`);
    for (const key of ["tokenIndex", "firstTokenIndex", "command", "commandPrefix", "field", "group", "fields", "expectedType"]) {{
      if (Object.hasOwn(expected, key)) {{
        assert.deepStrictEqual(diag[key], expected[key], `case ${{c.id}} diagnostic.${{key}} mismatch`);
      }}
    }}
    assert.equal(typeof res.error.message, "string");
    assert.ok(res.error.message.length > 0);
    assert.equal(typeof res.error.usage, "string");
    assert.ok(res.error.usage.length > 0);
  }} else {{
    assert.fail(`unknown outcome kind ${{expected.kind}}`);
  }}
}}
"#
    )
}

#[test]
fn emits_deterministic_dependency_free_qw_bundle_and_passes_corpus() {
    let canon = load_canon("canon/positive/qw.canon.json");
    let bundle_a = emit_typescript(&canon).expect("emit qw typescript");
    let bundle_b = emit_typescript(&canon).expect("emit qw typescript deterministically");
    assert_eq!(bundle_a, bundle_b, "emission must be deterministic");

    // Zero external package imports and zero unsafe dynamic constructs.
    for (name, src) in [
        ("cli.types.ts", &bundle_a.types_ts),
        ("cli.parser.ts", &bundle_a.parser_ts),
        ("cli.schemas.ts", &bundle_a.schemas_ts),
    ] {
        assert!(!src.is_empty(), "{name} must not be empty");
        assert!(
            !src.contains("eval(") && !src.contains("new Function"),
            "{name} must not use dynamic code execution"
        );
        assert!(
            !src.contains(": any") && !src.contains("as any"),
            "{name} must not use `any`"
        );
        for line in src.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("import ") {
                assert!(
                    trimmed.contains("\"./") || trimmed.contains("'./"),
                    "{name} has external import: {line}"
                );
            }
        }
    }

    let temp_dir = std::env::temp_dir().join(format!("wesley-cli-ts-qw-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle_a);

    let vectors = load_json("argv/qw-argv.json");
    let script = build_argv_harness_script(&vectors, "1.0.0");
    run_js_harness(&temp_dir, "test_qw.ts", &script);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn emits_numeric_and_list_bundle_and_passes_corpus() {
    let canon = load_canon("canon/positive/numeric-and-list.canon.json");
    let bundle = emit_typescript(&canon).expect("emit numeric-and-list typescript");

    let temp_dir = std::env::temp_dir().join(format!("wesley-cli-ts-num-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle);

    let vectors = load_json("argv/numeric-and-list-argv.json");
    let script = build_argv_harness_script(&vectors, "0.1.0");
    run_js_harness(&temp_dir, "test_num.ts", &script);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn render_usage_is_pure_and_handles_hostile_prototype_keys() {
    let canon = load_canon("canon/positive/qw.canon.json");
    let bundle = emit_typescript(&canon).expect("emit qw typescript");
    let usage_facts = load_json("usage/qw-usage.json");
    let facts_json = serde_json::to_string(&usage_facts).expect("serialize usage facts");

    let temp_dir = std::env::temp_dir().join(format!("wesley-cli-ts-usage-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle);

    let script = format!(
        r#"import assert from "node:assert/strict";
import {{ parseCli, renderUsage }} from "./cli.parser.ts";

const usageFacts = {facts_json};

const rootUsage = renderUsage();
assert.equal(renderUsage(""), rootUsage);
assert.equal(renderUsage("unknown"), rootUsage);
assert.equal(renderUsage("__proto__"), rootUsage);
assert.equal(renderUsage("constructor"), rootUsage);
assert.equal(renderUsage("toString"), rootUsage);
assert.equal(renderUsage("valueOf"), rootUsage);
assert.ok(!rootUsage.includes("\r\n"), "usage must use LF line endings");

for (const node of usageFacts.nodes) {{
  const text = renderUsage(node.id === "" ? undefined : node.id);
  assert.ok(text.includes(node.intent), `usage for '${{node.id}}' must include intent`);
  if (node.description) {{
    assert.ok(text.includes(node.description), `usage for '${{node.id}}' must include description`);
  }}
  for (const sub of node.subcommands ?? []) {{
    assert.ok(text.includes(sub), `usage for '${{node.id}}' must include subcommand ${{sub}}`);
  }}
  for (const pos of node.positionals ?? []) {{
    assert.ok(text.includes(pos.name), `usage for '${{node.id}}' must include positional ${{pos.name}}`);
  }}
  for (const flag of node.flags ?? []) {{
    assert.ok(text.includes(flag.long), `usage for '${{node.id}}' must include flag ${{flag.long}}`);
    if (flag.short) {{
      assert.ok(text.includes(flag.short), `usage for '${{node.id}}' must include short ${{flag.short}}`);
    }}
  }}
  for (const grp of node.exclusiveGroups ?? []) {{
    assert.ok(text.includes(grp.group), `usage for '${{node.id}}' must include exclusive group ${{grp.group}}`);
  }}
}}

// Hostile __proto__ / constructor command and argument values must not pollute Object.prototype.
const protoRes = parseCli(["__proto__"]);
assert.equal(protoRes.ok, false);
assert.equal(protoRes.error.diagnostic.code, "cli.unknown_command");

const ctorRes = parseCli(["constructor"]);
assert.equal(ctorRes.ok, false);
assert.equal(ctorRes.error.diagnostic.code, "cli.unknown_command");

const installProto = parseCli(["install", "--root", "__proto__", "--lock", "constructor"]);
assert.equal(installProto.ok, true);
assert.equal(installProto.value.kind, "command");
assert.equal(Object.getPrototypeOf(installProto.value.invocation.args), Object.prototype);
assert.equal(({{}}).root, undefined);
"#
    );

    run_js_harness(&temp_dir, "test_usage.ts", &script);
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn emits_result_types_and_schemas_for_qw_and_unicode_literals() {
    let qw = load_canon("canon/positive/qw.canon.json");
    let qw_bundle = emit_typescript(&qw).expect("emit qw");
    assert!(
        qw_bundle
            .types_ts
            .contains("export interface InstallResult")
    );
    assert!(
        qw_bundle
            .types_ts
            .contains("export type VerifyMode = \"FAST\" | \"FULL\"")
    );
    assert!(qw_bundle.schemas_ts.contains("qw.install.result"));

    let num = load_canon("canon/positive/numeric-and-list.canon.json");
    let num_bundle = emit_typescript(&num).expect("emit num");
    // Unicode em-dash and Omega from tool.intent must be preserved safely.
    assert!(
        num_bundle.parser_ts.contains("Omega")
            || num_bundle.parser_ts.contains("Ω")
            || num_bundle.parser_ts.contains("\\u03a9")
            || num_bundle.parser_ts.contains("\\u03A9"),
        "Unicode intent must be emitted safely"
    );
}

#[test]
fn emitted_typescript_typechecks_under_strict_tsc() {
    let qw = load_canon("canon/positive/qw.canon.json");
    let bundle = emit_typescript(&qw).expect("emit qw");
    let temp_dir = std::env::temp_dir().join(format!("wesley_cli_ts_tsc_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle);

    let tsconfig = serde_json::json!({
        "compilerOptions": {
            "strict": true,
            "noUncheckedIndexedAccess": true,
            "exactOptionalPropertyTypes": true,
            "target": "ES2022",
            "module": "NodeNext",
            "moduleResolution": "NodeNext",
            "allowImportingTsExtensions": true,
            "noEmit": true,
            "skipLibCheck": true
        },
        "include": ["cli.types.ts", "cli.parser.ts", "cli.schemas.ts"]
    });
    fs::write(
        temp_dir.join("tsconfig.json"),
        serde_json::to_string_pretty(&tsconfig).expect("serialize tsconfig"),
    )
    .expect("write tsconfig.json");

    let direct_tsc = Command::new("tsc")
        .args(["--project", "tsconfig.json"])
        .current_dir(&temp_dir)
        .output();

    let out = match direct_tsc {
        Ok(out) => out,
        Err(_) => Command::new("bunx")
            .args([
                "--package",
                "typescript",
                "tsc",
                "--project",
                "tsconfig.json",
            ])
            .current_dir(&temp_dir)
            .output()
            .expect("run tsc via bunx"),
    };

    assert!(
        out.status.success(),
        "tsc --strict --noUncheckedIndexedAccess --exactOptionalPropertyTypes failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn rejects_ts_reserved_and_colliding_type_names() {
    let mut reserved = load_canon("canon/positive/qw.canon.json");
    if let Some(wesley_cli_canon::TypeDef::Enum(def)) = reserved
        .types
        .iter_mut()
        .find(|t| matches!(t, wesley_cli_canon::TypeDef::Enum(_)))
    {
        def.name = "string".to_owned();
    }
    for cmd in &mut reserved.commands {
        for flag in &mut cmd.flags {
            if flag.arg_type.kind == wesley_cli_canon::ArgTypeKind::Enum {
                flag.arg_type.name = "string".to_owned();
            }
        }
    }
    let err = emit_typescript(&reserved).expect_err("must reject TS reserved keyword `string`");
    assert!(
        err.to_string().contains("string"),
        "unexpected error: {err}"
    );

    let mut collision = load_canon("canon/positive/qw.canon.json");
    collision.commands[0].args_type = "CliArgs".to_owned();
    let err = emit_typescript(&collision).expect_err("must reject built-in export `CliArgs`");
    assert!(
        err.to_string().contains("CliArgs"),
        "unexpected error: {err}"
    );

    let mut duplicate = load_canon("canon/positive/qw.canon.json");
    duplicate.commands[0].args_type = "VerifyMode".to_owned();
    let err = emit_typescript(&duplicate).expect_err("must reject duplicate type `VerifyMode`");
    assert!(
        err.to_string().contains("VerifyMode"),
        "unexpected error: {err}"
    );
}
