//! RED -> GREEN behavioral and conformance tests for `wesley-cli-typescript` (RFC 0001 §4 & §6).

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_typescript::{
    TypeScriptBundle, TypeScriptEmitOptions, emit_typescript, emit_typescript_with_options,
};

const PARLEY_VOUS_REPO: &str = "https://github.com/flyingrobots/parley-vous.git";
const PARLEY_VOUS_REV: &str = "e540b3217ae5bfba3bd0b7ad5826879e1b471ee4";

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

fn run_checked(cmd: &mut Command, context: &str) {
    let out = cmd
        .output()
        .unwrap_or_else(|err| panic!("failed to spawn {context}: {err}"));
    assert!(
        out.status.success(),
        "{context} failed (status={:?}):\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

fn ensure_pinned_parley_vous_package() -> &'static PathBuf {
    static PKG_DIR: OnceLock<PathBuf> = OnceLock::new();
    PKG_DIR.get_or_init(|| {
        if let Some(override_dir) = std::env::var_os("PARLEY_VOUS_PACKAGE_DIR") {
            let pkg_dir = PathBuf::from(override_dir);
            assert!(
                pkg_dir.join("package.json").is_file()
                    && pkg_dir.join("dist/write.js").is_file()
                    && pkg_dir.join("dist/types/write/index.d.ts").is_file()
                    && pkg_dir
                        .join("dist/types-secret-shapes/index.d.ts")
                        .is_file(),
                "PARLEY_VOUS_PACKAGE_DIR ({}) must contain built parley-vous package (package.json, dist/write.js, dist/types/write/index.d.ts, and dist/types-secret-shapes/index.d.ts)",
                pkg_dir.display(),
            );
            return pkg_dir;
        }

        let cache_root = repo_root().join("target/parley-vous-pinned");
        let checkout_dir = cache_root.join(PARLEY_VOUS_REV);
        let pkg_dir = checkout_dir.join("packages/parley-vous");

        let ready = pkg_dir.join("dist/write.js").is_file()
            && pkg_dir.join("dist/types/write/index.d.ts").is_file()
            && pkg_dir
                .join("dist/types-secret-shapes/index.d.ts")
                .is_file()
            && checkout_dir.join("node_modules").is_dir()
            && Command::new("git")
                .args(["-C", checkout_dir.to_str().expect("utf8 path"), "rev-parse", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == PARLEY_VOUS_REV);

        if ready {
            return pkg_dir;
        }

        fs::create_dir_all(&cache_root).expect("create parley-vous cache root");
        let staging_dir = cache_root.join(format!(".tmp-{PARLEY_VOUS_REV}-{}", std::process::id()));
        if staging_dir.exists() {
            fs::remove_dir_all(&staging_dir).expect("clean stale parley-vous staging dir");
        }
        fs::create_dir_all(&staging_dir).expect("create parley-vous staging dir");

        run_checked(
            Command::new("git").arg("init").current_dir(&staging_dir),
            "git init parley-vous",
        );
        run_checked(
            Command::new("git")
                .args(["remote", "add", "origin", PARLEY_VOUS_REPO])
                .current_dir(&staging_dir),
            "git remote add parley-vous",
        );
        run_checked(
            Command::new("git")
                .args(["fetch", "--depth", "1", "origin", PARLEY_VOUS_REV])
                .current_dir(&staging_dir),
            "git fetch pinned parley-vous",
        );
        run_checked(
            Command::new("git")
                .args(["checkout", "--detach", "FETCH_HEAD"])
                .current_dir(&staging_dir),
            "git checkout pinned parley-vous",
        );
        run_checked(
            Command::new("bun")
                .args(["install", "--frozen-lockfile"])
                .current_dir(&staging_dir),
            "bun install pinned parley-vous",
        );
        run_checked(
            Command::new("bun")
                .args(["run", "build:writer"])
                .current_dir(staging_dir.join("packages/parley-vous")),
            "bun run build:writer in pinned parley-vous",
        );
        run_checked(
            Command::new(staging_dir.join("node_modules/.bin/tsc"))
                .args([
                    "--ignoreConfig",
                    "--target",
                    "ES2022",
                    "--module",
                    "ESNext",
                    "--moduleResolution",
                    "bundler",
                    "--allowImportingTsExtensions",
                    "--rewriteRelativeImportExtensions",
                    "--strict",
                    "--noUncheckedIndexedAccess",
                    "--skipLibCheck",
                    "--types",
                    "bun-types",
                    "--declaration",
                    "--emitDeclarationOnly",
                    "--rootDir",
                    "src",
                    "--outDir",
                    "dist/types",
                    "src/write/index.ts",
                ])
                .current_dir(staging_dir.join("packages/parley-vous")),
            "tsc emit declarations for pinned parley-vous/write",
        );
        run_checked(
            Command::new(staging_dir.join("node_modules/.bin/tsc"))
                .args([
                    "--ignoreConfig",
                    "--target",
                    "ES2022",
                    "--module",
                    "ESNext",
                    "--moduleResolution",
                    "bundler",
                    "--resolveJsonModule",
                    "--allowImportingTsExtensions",
                    "--rewriteRelativeImportExtensions",
                    "--strict",
                    "--noUncheckedIndexedAccess",
                    "--skipLibCheck",
                    "--declaration",
                    "--emitDeclarationOnly",
                    "--rootDir",
                    "src",
                    "--outDir",
                    "../../packages/parley-vous/dist/types-secret-shapes",
                    "src/index.ts",
                ])
                .current_dir(staging_dir.join("shared/secret-shapes")),
            "tsc emit declarations for pinned @flyingrobots/secret-shapes",
        );

        if checkout_dir.exists() {
            if !pkg_dir.join("dist/types/write/index.d.ts").is_file()
                || !pkg_dir
                    .join("dist/types-secret-shapes/index.d.ts")
                    .is_file()
            {
                let _ = fs::remove_dir_all(&checkout_dir);
                fs::rename(&staging_dir, &checkout_dir)
                    .expect("replace incomplete parley-vous cache");
            } else {
                let _ = fs::remove_dir_all(&staging_dir);
            }
        } else if let Err(err) = fs::rename(&staging_dir, &checkout_dir) {
            if checkout_dir.exists() {
                let _ = fs::remove_dir_all(&staging_dir);
            } else {
                panic!(
                    "failed to move pinned parley-vous staging dir {} -> {}: {err}",
                    staging_dir.display(),
                    checkout_dir.display(),
                );
            }
        }

        assert!(
            pkg_dir.join("dist/write.js").is_file(),
            "pinned parley-vous build did not produce {}",
            pkg_dir.join("dist/write.js").display(),
        );
        assert!(
            pkg_dir.join("dist/types/write/index.d.ts").is_file(),
            "pinned parley-vous declaration emit did not produce {}",
            pkg_dir.join("dist/types/write/index.d.ts").display(),
        );
        assert!(
            pkg_dir
                .join("dist/types-secret-shapes/index.d.ts")
                .is_file(),
            "pinned secret-shapes declaration emit did not produce {}",
            pkg_dir
                .join("dist/types-secret-shapes/index.d.ts")
                .display(),
        );
        pkg_dir
    })
}

fn install_pinned_parley_vous(dir: &Path) {
    let pkg_dir = ensure_pinned_parley_vous_package();
    let node_modules = dir.join("node_modules");
    fs::create_dir_all(&node_modules).expect("create node_modules dir");
    let link_path = node_modules.join("parley-vous");
    if link_path.exists() || link_path.symlink_metadata().is_ok() {
        let _ = fs::remove_file(&link_path);
        let _ = fs::remove_dir_all(&link_path);
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(pkg_dir, &link_path).expect("symlink pinned parley-vous");
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(pkg_dir, &link_path).expect("symlink pinned parley-vous");
}

fn assert_strict_tsc(dir: &Path, include: &[&str]) {
    assert_strict_tsc_with_paths(dir, include, None);
}

fn assert_strict_tsc_with_paths(dir: &Path, include: &[&str], paths: Option<Value>) {
    let mut compiler_options = serde_json::json!({
        "strict": true,
        "noUncheckedIndexedAccess": true,
        "exactOptionalPropertyTypes": true,
        "target": "ES2022",
        "module": "NodeNext",
        "moduleResolution": "NodeNext",
        "allowImportingTsExtensions": true,
        "noEmit": true,
        "skipLibCheck": true
    });
    if let Some(paths_map) = paths {
        compiler_options
            .as_object_mut()
            .expect("compilerOptions object")
            .insert("paths".to_owned(), paths_map);
    }
    let tsconfig = serde_json::json!({
        "compilerOptions": compiler_options,
        "include": include
    });
    fs::write(
        dir.join("tsconfig.json"),
        serde_json::to_string_pretty(&tsconfig).expect("serialize tsconfig"),
    )
    .expect("write tsconfig.json");

    let local_tsc = repo_root().join("node_modules/.bin/tsc");
    let out = if local_tsc.is_file() {
        Command::new(&local_tsc)
            .args(["--project", "tsconfig.json"])
            .current_dir(dir)
            .output()
            .expect("run local node_modules/.bin/tsc")
    } else {
        match Command::new("tsc")
            .args(["--project", "tsconfig.json"])
            .current_dir(dir)
            .output()
        {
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
        }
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
    install_pinned_parley_vous(&temp_dir);

    let script = r#"import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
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

const sandboxRoot = mkdtempSync(join(tmpdir(), "wesley-parley-sandbox-"));
let sandboxCounter = 0;

const makeEnv = () => {
  const dir = mkdtempSync(join(sandboxRoot, `case-${++sandboxCounter}-`));
  const stdoutLines: string[] = [];
  const stderrLines: string[] = [];
  return {
    dir,
    stdoutLines,
    stderrLines,
    opts: {
      cwd: dir,
      home: dir,
      env: {},
      history: null as null,
      stdout: { write(line: string) { stdoutLines.push(line); } },
      stderr: { write(line: string) { stderrLines.push(line); } },
    },
  };
};

const parseJsonl = (chunks: string[]) =>
  chunks
    .join("")
    .split("\n")
    .filter((line) => line.length > 0)
    .map((line) => JSON.parse(line) as Record<string, unknown>);

try {
  // 2. Valid multi-segment command invocation: real bootstrap, receipt head, handler dispatch, and end.
  {
    const io = makeEnv();
    let handled: unknown = null;
    let receiptPath = "";
    const status = await runParleyCli(
      ["warpspace", "verify", "--mode", "FULL", "/tmp/ws"],
      (run, invocation) => {
        receiptPath = run.receiptPath;
        handled = invocation;
      },
      io.opts,
    );
    assert.equal(status, 0);
    assert.deepStrictEqual(handled, {
      command: "warpspace.verify",
      args: { mode: "FULL", roots: ["/tmp/ws"] },
    });
    assert.equal(io.stderrLines.length, 0);
    const stdoutEvents = parseJsonl(io.stdoutLines);
    assert.equal(stdoutEvents[0]?.event, "run");
    assert.equal(stdoutEvents[0]?.tool, "qw");
    assert.equal(stdoutEvents[0]?.v, "1.0.0");
    assert.equal(stdoutEvents[stdoutEvents.length - 1]?.event, "end");
    assert.equal(stdoutEvents[stdoutEvents.length - 1]?.status, 0);

    const receiptEvents = parseJsonl([readFileSync(receiptPath, "utf8")]);
    assert.equal(receiptEvents[0]?.event, "receipt.head");
    assert.deepStrictEqual(receiptEvents[0]?.resolved, {
      command: "warpspace.verify",
      args: { mode: "FULL", roots: ["/tmp/ws"] },
    });
    assert.equal(receiptEvents[receiptEvents.length - 1]?.event, "end");
    assert.equal(receiptEvents[receiptEvents.length - 1]?.status, 0);
  }

  // 3. Allowed result emission on install command carries qw.install.result@1.0.0 on stdout and receipt.
  {
    const io = makeEnv();
    let receiptPath = "";
    const status = await runParleyCli(
      ["install", "--root", "/tmp/ws"],
      (run, invocation) => {
        receiptPath = run.receiptPath;
        assert.equal(invocation.command, "install");
        run.result(
          {
            event: "install.result",
            kind: "install",
            lockPath: "/tmp/ws/qw.lock",
            manifestPath: "/tmp/ws/qw.toml",
            ok: true,
            root: invocation.args.root ?? "/tmp/ws",
          },
          { id: "qw.install.result", version: "1.0.0" },
        );
      },
      io.opts,
    );
    assert.equal(status, 0);
    assert.equal(io.stderrLines.length, 0);
    const stdoutEvents = parseJsonl(io.stdoutLines);
    const resultEvent = stdoutEvents.find((e) => e.event === "install.result");
    assert.ok(resultEvent, "stdout must contain emitted install.result");
    assert.deepStrictEqual(resultEvent._schema, {
      id: "qw.install.result",
      version: "1.0.0",
    });
    assert.equal(resultEvent.ok, true);
    const receiptEvents = parseJsonl([readFileSync(receiptPath, "utf8")]);
    assert.ok(
      receiptEvents.some((e) => e.event === "install.result"),
      "receipt must record emitted install.result",
    );
  }

  // 4. Writer-owned flags (--human, --humanize, --dry-run) before `--` vs after `--`.
  {
    // Before `--`: --human and --dry-run are handled by parley-vous/write.
    const io = makeEnv();
    let sawDryRun = false;
    let receiptPath = "";
    const status = await runParleyCli(
      ["--human", "--dry-run", "install", "--root", "/tmp/ws"],
      (run) => {
        sawDryRun = run.dryRun;
        receiptPath = run.receiptPath;
        run.result(
          {
            event: "install.result",
            kind: "install",
            lockPath: "/tmp/ws/qw.lock",
            manifestPath: "/tmp/ws/qw.toml",
            ok: true,
            root: "/tmp/ws",
          },
          { id: "qw.install.result", version: "1.0.0" },
        );
      },
      io.opts,
    );
    assert.equal(status, 0);
    assert.equal(sawDryRun, true, "--dry-run before -- must set run.dryRun=true");
    const stdoutText = io.stdoutLines.join("");
    assert.ok(
      stdoutText.startsWith("install.result:"),
      `--human must render prose on stdout, got: ${stdoutText}`,
    );
    const receiptEvents = parseJsonl([readFileSync(receiptPath, "utf8")]);
    assert.equal(receiptEvents[0]?.dry_run, true);
  }

  {
    // Before `--`: --humanize renders human prose on stdout too.
    const io = makeEnv();
    const status = await runParleyCli(
      ["--humanize", "install", "--root", "/tmp/ws"],
      (run) => {
        run.result(
          {
            event: "install.result",
            kind: "install",
            lockPath: "/tmp/ws/qw.lock",
            manifestPath: "/tmp/ws/qw.toml",
            ok: true,
            root: "/tmp/ws",
          },
          { id: "qw.install.result", version: "1.0.0" },
        );
      },
      io.opts,
    );
    assert.equal(status, 0);
    assert.ok(
      io.stdoutLines.join("").startsWith("install.result:"),
      `--humanize must render prose on stdout, got: ${io.stdoutLines.join("")}`,
    );
  }

  {
    // After `--`: writer-owned flag tokens are treated as ordinary positional arguments.
    const io = makeEnv();
    let handled: unknown = null;
    let sawDryRun = true;
    const status = await runParleyCli(
      ["warpspace", "verify", "--", "--human", "--schema", "--dry-run"],
      (run, invocation) => {
        sawDryRun = run.dryRun;
        handled = invocation;
      },
      io.opts,
    );
    assert.equal(status, 0);
    assert.equal(sawDryRun, false, "--dry-run after -- must not enable dryRun");
    assert.deepStrictEqual(handled, {
      command: "warpspace.verify",
      args: { mode: "FAST", roots: ["--human", "--schema", "--dry-run"] },
    });
    const stdoutEvents = parseJsonl(io.stdoutLines);
    assert.equal(stdoutEvents[0]?.event, "run", "--human after -- must not switch stdout to prose");
  }

  // 5. Help short-circuit (root, branch, leaf) without running command handler or writing a receipt.
  for (const [argv, expectedNode] of [
    [["--help"], undefined],
    [["warpspace", "--help"], "warpspace"],
    [["install", "-h"], "install"],
  ] as const) {
    const io = makeEnv();
    let handlerCalled = false;
    const status = await runParleyCli(
      [...argv],
      () => { handlerCalled = true; },
      io.opts,
    );
    assert.equal(status, 0);
    assert.equal(handlerCalled, false, `help ${argv.join(" ")} must not run command handler`);
    assert.equal(io.stdoutLines.join(""), renderUsage(expectedNode));
    assert.equal(io.stderrLines.length, 0);
    assert.deepStrictEqual(readdirSync(io.dir), [], "help short-circuit must not write a receipt");
  }

  // 6. Version short-circuit without running command handler or writing a receipt.
  {
    const io = makeEnv();
    let handlerCalled = false;
    const status = await runParleyCli(
      ["--version"],
      () => { handlerCalled = true; },
      io.opts,
    );
    assert.equal(status, 0);
    assert.equal(handlerCalled, false, "--version must not run command handler");
    assert.equal(io.stdoutLines.join(""), "1.0.0\n");
    assert.equal(io.stderrLines.length, 0);
    assert.deepStrictEqual(readdirSync(io.dir), [], "--version must not write a receipt");
  }

  // 7. Invalid argv must emit real parley-vous startup.arguments_invalid and exit 3 without running handler.
  for (const badArgv of [
    ["unknown-cmd"],
    ["install", "--unknown-flag"],
  ]) {
    const io = makeEnv();
    let handlerCalled = false;
    const status = await runParleyCli(
      badArgv,
      () => { handlerCalled = true; },
      io.opts,
    );
    assert.equal(status, 3, `invalid argv ${badArgv.join(" ")} must exit 3`);
    assert.equal(handlerCalled, false, `invalid argv ${badArgv.join(" ")} must not run handler`);
    assert.equal(io.stdoutLines.length, 0);
    const stderrEvents = parseJsonl(io.stderrLines);
    assert.equal(stderrEvents.length, 1);
    const failed = stderrEvents[0]!;
    assert.equal(failed.event, "startup.failed");
    assert.equal(failed.code, "startup.arguments_invalid");
    assert.deepStrictEqual(failed._schema, {
      id: "parley-vous.startup.failed",
      version: "1.0.0",
    });
  }

  {
    // Invalid argv with --human must still exit 3 and render human startup failure on stderr.
    const io = makeEnv();
    let handlerCalled = false;
    const status = await runParleyCli(
      ["--human", "unknown-cmd"],
      () => { handlerCalled = true; },
      io.opts,
    );
    assert.equal(status, 3);
    assert.equal(handlerCalled, false);
    assert.equal(io.stdoutLines.length, 0);
    assert.ok(
      io.stderrLines.join("").includes("startup.arguments_invalid"),
      `--human invalid argv must render startup.arguments_invalid prose on stderr, got: ${io.stderrLines.join("")}`,
    );
  }

  // 8. --schema discovery must not run command handler and must emit command + schema lines.
  {
    const io = makeEnv();
    let handlerCalled = false;
    const status = await runParleyCli(
      ["--schema"],
      () => { handlerCalled = true; },
      io.opts,
    );
    assert.equal(status, 0);
    assert.equal(handlerCalled, false, "--schema must not run command handler");
    assert.equal(io.stderrLines.length, 0);
    const stdoutEvents = parseJsonl(io.stdoutLines);
    assert.equal(stdoutEvents[0]?.event, "run");
    const commandLines = stdoutEvents.filter((e) => e.event === "command");
    const commands = commandLines.map((e) => e.name).sort();
    assert.deepStrictEqual(commands, ["install", "warpspace.verify"]);
    const installCmd = commandLines.find((e) => e.name === "install");
    const verifyCmd = commandLines.find((e) => e.name === "warpspace.verify");
    assert.ok(
      Array.isArray(installCmd?.emits) &&
        installCmd.emits.some(
          (e: Record<string, unknown>) => e.id === "qw.install.result" && e.version === "1.0.0",
        ),
      "install command discovery must authorize qw.install.result@1.0.0",
    );
    assert.ok(
      Array.isArray(verifyCmd?.emits) &&
        !verifyCmd.emits.some((e: Record<string, unknown>) => e.id === "qw.install.result"),
      "warpspace.verify command discovery must not claim qw.install.result",
    );
    const installSchema = stdoutEvents.find(
      (e) => e.event === "schema" && e.id === "qw.install.result" && e.version === "1.0.0",
    );
    assert.ok(installSchema, "--schema must emit schema line for qw.install.result@1.0.0");
    assert.equal(typeof installSchema.schema, "object");
    assert.equal(stdoutEvents[stdoutEvents.length - 1]?.event, "end");
    assert.equal(stdoutEvents[stdoutEvents.length - 1]?.status, 0);
  }
} finally {
  rmSync(sandboxRoot, { recursive: true, force: true });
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
    install_pinned_parley_vous(&temp_dir);
    let pkg_dir = ensure_pinned_parley_vous_package();
    let dts_path = pkg_dir.join("dist/types/write/index.d.ts");
    let secret_shapes_dts = pkg_dir.join("dist/types-secret-shapes/index.d.ts");
    assert_strict_tsc_with_paths(
        &temp_dir,
        &[
            "cli.types.ts",
            "cli.parser.ts",
            "cli.schemas.ts",
            "cli.parley.ts",
        ],
        Some(serde_json::json!({
            "parley-vous/write": [dts_path.to_str().expect("utf8 d.ts path")],
            "@flyingrobots/secret-shapes": [secret_shapes_dts.to_str().expect("utf8 secret-shapes d.ts path")]
        })),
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

#[test]
fn emits_parley_vous_message_and_cli_result_in_parley_tool() {
    let mut canon = load_canon("canon/positive/qw.canon.json");
    canon.results.push(wesley_cli_canon::ResultSpec {
        id: "qw.repo.observed".to_owned(),
        version: "1.2.0".to_owned(),
        root_type: "RepoObserved".to_owned(),
    });
    canon.types.push(wesley_cli_canon::TypeDef::Object(
        wesley_cli_canon::ObjectDef {
            name: "RepoObserved".to_owned(),
            description: None,
            fields: vec![wesley_cli_canon::ObjectFieldDef {
                name: "stars".to_owned(),
                field_type: wesley_cli_canon::TypeRef::Scalar {
                    name: wesley_cli_canon::ScalarKind::Int,
                    nullable: false,
                },
                description: None,
            }],
        },
    ));
    canon.commands[0].emits.push(wesley_cli_canon::ResultRef {
        id: "qw.repo.observed".to_owned(),
        version: "1.2.0".to_owned(),
    });

    let bundle = emit_typescript_with_options(
        &canon,
        TypeScriptEmitOptions {
            zod: false,
            parley_vous: true,
        },
    )
    .expect("emit typescript with parley-vous");
    assert!(bundle.schemas_ts.contains("qw.repo.observed"));
    let parley_ts = bundle.parley_ts.as_deref().expect("cli.parley.ts");
    assert!(parley_ts.contains("qw.repo.observed"));
    assert!(parley_ts.contains("1.2.0"));
}
