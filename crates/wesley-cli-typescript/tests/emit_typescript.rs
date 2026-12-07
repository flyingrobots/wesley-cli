//! RED -> GREEN behavioral and conformance tests for `wesley-cli-typescript` (RFC 0001 §4 & §6).

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_typescript::{
    TypeScriptBundle, TypeScriptEmitOptions, emit_typescript, emit_typescript_with_options,
};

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

fn install_mock_parley_vous(dir: &Path) {
    // Install a faithful local test double of the pinned `parley-vous/write` public API
    // so `tsc`, `bun`, and `node` can typecheck and execute the integration witness deterministically.
    let pkg_dir = dir.join("node_modules/parley-vous");
    fs::create_dir_all(&pkg_dir).expect("create mock parley-vous dir");
    fs::write(
        pkg_dir.join("package.json"),
        r#"{
  "name": "parley-vous",
  "version": "0.1.0",
  "type": "module",
  "exports": {
    "./write": {
      "types": "./write.d.ts",
      "default": "./write.mjs"
    }
  }
}
"#,
    )
    .expect("write mock parley-vous package.json");
    fs::write(
        pkg_dir.join("write.d.ts"),
        r#"export interface Effects {
  reads: string[];
  writes: string[];
  network: boolean;
  idempotent: boolean;
}
export interface SchemaRef {
  readonly id: string;
  readonly version: string;
}
export interface EmittedType extends SchemaRef {
  readonly schema?: Record<string, unknown>;
}
export interface CommandSpec {
  readonly intent: string;
  readonly effects: Effects;
  readonly secrets?: readonly string[];
  readonly emits: readonly EmittedType[];
  readonly errors?: readonly EmittedType[];
}
export interface ToolSpec {
  readonly name: string;
  readonly version: string;
  readonly commands: Readonly<Record<string, CommandSpec>>;
  readonly retention: { readonly count: number };
}
export interface Sink {
  write(line: string): void;
}
export interface Run {
  readonly id: string;
  readonly command: string;
}
export interface MainOptions {
  cwd?: string;
  env?: Record<string, string | undefined>;
  home?: string;
  stdout?: Sink;
  stderr?: Sink;
  resolved?: (args: string[], command: string) => Record<string, unknown> | Promise<Record<string, unknown>>;
}
export type Handler = (run: Run, args: string[]) => void | Promise<void>;
export function defineTool(spec: ToolSpec): ToolSpec;
export function main(
  spec: ToolSpec,
  argv: readonly string[],
  handler: Handler,
  opts?: MainOptions,
): Promise<number>;
"#,
    )
    .expect("write mock parley-vous write.d.ts");
    fs::write(
        pkg_dir.join("write.mjs"),
        r#"export function defineTool(spec) {
  if (!spec.name) throw new TypeError("tool name is never empty");
  if (!spec.version) throw new TypeError("tool version is never empty");
  if (!Object.keys(spec.commands).length) throw new TypeError("a tool has at least one command");
  if (!Number.isInteger(spec.retention?.count) || spec.retention.count < 1) {
    throw new TypeError("retention.count must be a positive integer (spec §5.1)");
  }
  for (const [name, c] of Object.entries(spec.commands)) {
    if (!c.intent) throw new TypeError(`command ${name} needs an intent`);
    for (const e of c.emits) {
      if (!e.id || !/^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$/.test(e.version)) {
        throw new TypeError(`command ${name} emits an invalid type ${e.id}@${e.version}`);
      }
    }
  }
  return spec;
}

const OWN_FLAGS = new Set(["--human", "--humanize", "--dry-run", "--schema", "--help", "-h"]);

export async function main(spec, argv, handler, opts = {}) {
  const events = globalThis.__parleyTrace ?? [];
  events.push(`main:${argv.slice(1).join(" ")}`);
  const rawArgs = argv.slice(1);
  const dash = rawArgs.indexOf("--");
  const own = dash === -1 ? rawArgs : rawArgs.slice(0, dash);
  const after = dash === -1 ? [] : rawArgs.slice(dash + 1);
  const discovery = own.includes("--schema") ? "schema" : own.includes("--help") || own.includes("-h") ? "help" : null;
  const args = own.filter((a) => !OWN_FLAGS.has(a));
  const names = Object.keys(spec.commands);
  const named = args.length > 0 && Object.hasOwn(spec.commands, args[0]);
  const commandName = named ? args[0] : names.length === 1 ? names[0] : undefined;
  const rest = [...(named ? args.slice(1) : args), ...after];

  if (!commandName && discovery === null) {
    opts.stderr?.write(JSON.stringify({ event: "startup.failed", code: "startup.unknown_command" }) + "\n");
    return 3;
  }

  try {
    const resolved = discovery
      ? { discovery, command: commandName }
      : await (opts.resolved ?? ((a, c) => ({ command: c, args: a })))(rest, commandName);
    events.push(`resolved:${JSON.stringify(resolved)}`);
  } catch (e) {
    const err = e instanceof Error ? e : new Error(String(e));
    opts.stderr?.write(
      JSON.stringify({
        event: "startup.failed",
        seq: 0,
        tool: spec.name,
        v: spec.version,
        code: "startup.arguments_invalid",
        problem: `the arguments could not be interpreted: ${err.message || err.name}`,
        remedy: "fix the arguments; see the command's --help",
      }) + "\n",
    );
    return 3;
  }

  if (discovery) {
    events.push(`discovery:${discovery}`);
    opts.stdout?.write(JSON.stringify({ event: "command", discovery }) + "\n");
    return 0;
  }

  events.push(`handler:${commandName}`);
  await handler({ id: "01TEST", command: commandName }, rest);
  return 0;
}
"#,
    )
    .expect("write mock parley-vous write.mjs");
}

fn assert_strict_tsc(dir: &Path, include: &[&str]) {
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
        "include": include
    });
    fs::write(
        dir.join("tsconfig.json"),
        serde_json::to_string_pretty(&tsconfig).expect("serialize tsconfig"),
    )
    .expect("write tsconfig.json");

    let direct_tsc = Command::new("tsc")
        .args(["--project", "tsconfig.json"])
        .current_dir(dir)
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
            .current_dir(dir)
            .output()
            .expect("run tsc via bunx"),
    };

    assert!(
        out.status.success(),
        "tsc --strict --noUncheckedIndexedAccess --exactOptionalPropertyTypes failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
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
fn parley_vous_mode_emits_adapter_and_keeps_base_files_byte_identical() {
    let canon = load_canon("canon/positive/qw.canon.json");
    let bundle_default = emit_typescript(&canon).expect("emit default qw typescript");
    let bundle_parley_a = emit_typescript_with_options(
        &canon,
        TypeScriptEmitOptions {
            parley_vous: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit qw typescript with --parley-vous");
    let bundle_parley_b = emit_typescript_with_options(
        &canon,
        TypeScriptEmitOptions {
            parley_vous: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit qw typescript with --parley-vous deterministically");

    assert!(
        bundle_default.parley_ts.is_none(),
        "default mode must not emit cli.parley.ts"
    );
    let parley_ts = bundle_parley_a
        .parley_ts
        .as_deref()
        .expect("--parley-vous mode must emit cli.parley.ts");
    assert_eq!(
        bundle_parley_a, bundle_parley_b,
        "--parley-vous emission must be deterministic"
    );

    assert_eq!(
        bundle_default.types_ts, bundle_parley_a.types_ts,
        "cli.types.ts must remain byte-identical with --parley-vous"
    );
    assert_eq!(
        bundle_default.parser_ts, bundle_parley_a.parser_ts,
        "cli.parser.ts must remain byte-identical with --parley-vous"
    );
    assert_eq!(
        bundle_default.schemas_ts, bundle_parley_a.schemas_ts,
        "cli.schemas.ts must remain byte-identical with --parley-vous"
    );

    assert!(!parley_ts.is_empty(), "cli.parley.ts must not be empty");
    assert!(
        !parley_ts.contains("eval(") && !parley_ts.contains("new Function"),
        "cli.parley.ts must not use dynamic code execution"
    );
    assert!(
        !parley_ts.contains(": any") && !parley_ts.contains("as any"),
        "cli.parley.ts must not use `any`"
    );
    assert!(
        parley_ts.contains("\"parley-vous/write\"") || parley_ts.contains("'parley-vous/write'"),
        "cli.parley.ts must import from parley-vous/write"
    );
    assert!(
        parley_ts.contains("./cli.parser.ts")
            && parley_ts.contains("./cli.schemas.ts")
            && parley_ts.contains("./cli.types.ts"),
        "cli.parley.ts must wire cli.parser.ts, cli.schemas.ts, and cli.types.ts"
    );
}

#[test]
fn parley_vous_adapter_integration_witness() {
    let canon = load_canon("canon/positive/qw.canon.json");
    let bundle = emit_typescript_with_options(
        &canon,
        TypeScriptEmitOptions {
            parley_vous: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit qw typescript with --parley-vous");
    let parley_ts = bundle
        .parley_ts
        .as_deref()
        .expect("--parley-vous mode must emit cli.parley.ts");

    let temp_dir =
        std::env::temp_dir().join(format!("wesley-cli-ts-parley-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle);
    fs::write(temp_dir.join("cli.parley.ts"), parley_ts).expect("write cli.parley.ts");
    install_mock_parley_vous(&temp_dir);

    let script = r#"import assert from "node:assert/strict";
import { parleyTool, runParleyCli } from "./cli.parley.ts";
import { renderUsage } from "./cli.parser.ts";

// 1. Per-command emits associations must match Canon exactly.
assert.equal(parleyTool.name, "qw");
assert.equal(parleyTool.version, "1.0.0");
assert.deepStrictEqual(
  parleyTool.commands["install"]?.emits.map((e) => `${e.id}@${e.version}`),
  ["qw.install.result@1.0.0"],
);
assert.ok(parleyTool.commands["install"]?.emits[0]?.schema, "install emit must carry JSON Schema");
assert.deepStrictEqual(
  parleyTool.commands["warpspace.verify"]?.emits,
  [],
);

const makeIO = () => {
  const stdoutLines: string[] = [];
  const stderrLines: string[] = [];
  return {
    stdoutLines,
    stderrLines,
    stdout: { write(line: string) { stdoutLines.push(line); } },
    stderr: { write(line: string) { stderrLines.push(line); } },
  };
};

// 2. Valid multi-segment command invocation: call order & typed invocation.
{
  const trace: string[] = [];
  (globalThis as Record<string, unknown>).__parleyTrace = trace;
  const io = makeIO();
  let handled: unknown = null;
  const status = await runParleyCli(
    ["warpspace", "verify", "--mode", "FULL", "/tmp/ws"],
    (_run, invocation) => {
      trace.push(`app:${invocation.command}`);
      handled = invocation;
    },
    io,
  );
  assert.equal(status, 0);
  assert.deepStrictEqual(handled, {
    command: "warpspace.verify",
    args: { mode: "FULL", roots: ["/tmp/ws"] },
  });
  assert.equal(trace.length, 4);
  assert.ok(trace[0]!.startsWith("main:warpspace.verify"));
  assert.ok(trace[1]!.startsWith("resolved:"));
  assert.equal(trace[2], "handler:warpspace.verify");
  assert.equal(trace[3], "app:warpspace.verify");
}

// 3. Help short-circuit (root, branch, leaf) without running command handler.
for (const [argv, expectedNode] of [
  [["--help"], undefined],
  [["warpspace", "--help"], "warpspace"],
  [["install", "-h"], "install"],
] as const) {
  const trace: string[] = [];
  (globalThis as Record<string, unknown>).__parleyTrace = trace;
  const io = makeIO();
  let handlerCalled = false;
  const status = await runParleyCli(
    [...argv],
    () => { handlerCalled = true; },
    io,
  );
  assert.equal(status, 0);
  assert.equal(handlerCalled, false, `help ${argv.join(" ")} must not run command handler`);
  assert.equal(trace.length, 0, "help short-circuit must not start a command run");
  assert.equal(io.stdoutLines.join(""), renderUsage(expectedNode));
}

// 4. Version short-circuit without running command handler.
{
  const trace: string[] = [];
  (globalThis as Record<string, unknown>).__parleyTrace = trace;
  const io = makeIO();
  let handlerCalled = false;
  const status = await runParleyCli(
    ["--version"],
    () => { handlerCalled = true; },
    io,
  );
  assert.equal(status, 0);
  assert.equal(handlerCalled, false, "--version must not run command handler");
  assert.equal(trace.length, 0);
  assert.equal(io.stdoutLines.join(""), "1.0.0\n");
}

// 5. Invalid argv must emit startup.arguments_invalid and exit 3 without running handler.
for (const badArgv of [
  ["unknown-cmd"],
  ["install", "--unknown-flag"],
]) {
  const trace: string[] = [];
  (globalThis as Record<string, unknown>).__parleyTrace = trace;
  const io = makeIO();
  let handlerCalled = false;
  const status = await runParleyCli(
    badArgv,
    () => { handlerCalled = true; },
    io,
  );
  assert.equal(status, 3, `invalid argv ${badArgv.join(" ")} must exit 3`);
  assert.equal(handlerCalled, false, `invalid argv ${badArgv.join(" ")} must not run handler`);
  assert.equal(io.stderrLines.length, 1);
  const failed = JSON.parse(io.stderrLines[0]!);
  assert.equal(failed.event, "startup.failed");
  assert.equal(failed.code, "startup.arguments_invalid");
}

// 6. --schema discovery must not run command handler.
{
  const trace: string[] = [];
  (globalThis as Record<string, unknown>).__parleyTrace = trace;
  const io = makeIO();
  let handlerCalled = false;
  const status = await runParleyCli(
    ["--schema"],
    () => { handlerCalled = true; },
    io,
  );
  assert.equal(status, 0);
  assert.equal(handlerCalled, false, "--schema must not run command handler");
  assert.ok(trace.includes("discovery:schema"));
}
"#;

    run_js_harness(&temp_dir, "test_parley.ts", script);
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn emitted_typescript_typechecks_under_strict_tsc() {
    let qw = load_canon("canon/positive/qw.canon.json");
    let bundle = emit_typescript(&qw).expect("emit qw");
    let temp_dir = std::env::temp_dir().join(format!("wesley_cli_ts_tsc_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle);
    assert_strict_tsc(
        &temp_dir,
        &["cli.types.ts", "cli.parser.ts", "cli.schemas.ts"],
    );
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn parley_vous_typescript_typechecks_under_strict_tsc() {
    let qw = load_canon("canon/positive/qw.canon.json");
    let bundle = emit_typescript_with_options(
        &qw,
        TypeScriptEmitOptions {
            parley_vous: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit qw with --parley-vous");
    let parley_ts = bundle
        .parley_ts
        .as_deref()
        .expect("--parley-vous mode must emit cli.parley.ts");
    let temp_dir =
        std::env::temp_dir().join(format!("wesley_cli_ts_parley_tsc_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    write_bundle(&temp_dir, &bundle);
    fs::write(temp_dir.join("cli.parley.ts"), parley_ts).expect("write cli.parley.ts");
    install_mock_parley_vous(&temp_dir);
    assert_strict_tsc(
        &temp_dir,
        &[
            "cli.types.ts",
            "cli.parser.ts",
            "cli.schemas.ts",
            "cli.parley.ts",
        ],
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
