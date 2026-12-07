//! RED -> GREEN conformance and differential parity tests for optional `--zod` mode
//! (`crates/wesley-cli-typescript`, RFC 0001 §7.1).

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use wesley_cli_canon::{CanonV1, decode_strict_json};
use wesley_cli_schema::emit_schemas;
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

fn write_bundle_with_zod(dir: &Path, bundle: &TypeScriptBundle) {
    fs::write(dir.join("cli.types.ts"), &bundle.types_ts).expect("write cli.types.ts");
    fs::write(dir.join("cli.parser.ts"), &bundle.parser_ts).expect("write cli.parser.ts");
    fs::write(dir.join("cli.schemas.ts"), &bundle.schemas_ts).expect("write cli.schemas.ts");
    let zod_ts = bundle
        .zod_ts
        .as_deref()
        .expect("zod_ts must be Some when zod option is enabled");
    fs::write(dir.join("cli.zod.ts"), zod_ts).expect("write cli.zod.ts");
}

fn resolve_zod_node_modules() -> Option<PathBuf> {
    if let Ok(node_path) = std::env::var("NODE_PATH") {
        for entry in std::env::split_paths(&node_path) {
            if entry.join("zod").exists() {
                return Some(entry);
            }
        }
    }
    let repo_nm = repo_root().join("node_modules");
    if repo_nm.join("zod").exists() {
        return Some(repo_nm);
    }
    None
}

fn require_zod_node_modules() -> PathBuf {
    resolve_zod_node_modules().unwrap_or_else(|| {
        panic!(
            "`zod` package not found in NODE_PATH or {}/node_modules; run `bun install` at the repository root",
            repo_root().display()
        )
    })
}

fn link_node_modules(dir: &Path) {
    let nm_path = require_zod_node_modules();
    let target = dir.join("node_modules");
    if !target.exists() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(&nm_path, &target).expect("symlink node_modules for zod test");
    }
}

fn resolve_tsc_bin() -> PathBuf {
    let local_tsc = repo_root().join("node_modules/.bin/tsc");
    if local_tsc.exists() {
        return local_tsc;
    }
    if let Some(nm) = resolve_zod_node_modules() {
        let nm_tsc = nm.join(".bin/tsc");
        if nm_tsc.exists() {
            return nm_tsc;
        }
    }
    panic!(
        "`tsc` binary not found in {}/node_modules/.bin/tsc; run `bun install` at the repository root",
        repo_root().display()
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

#[test]
fn zod_mode_preserves_base_files_byte_identical_and_is_deterministic() {
    for fixture in [
        "canon/positive/qw.canon.json",
        "canon/positive/numeric-and-list.canon.json",
    ] {
        let canon = load_canon(fixture);
        let default_bundle = emit_typescript(&canon).expect("emit default");
        let off_bundle = emit_typescript_with_options(
            &canon,
            TypeScriptEmitOptions {
                zod: false,
                ..TypeScriptEmitOptions::default()
            },
        )
        .expect("emit zod=false");
        let on_a = emit_typescript_with_options(
            &canon,
            TypeScriptEmitOptions {
                zod: true,
                ..TypeScriptEmitOptions::default()
            },
        )
        .expect("emit zod=true (A)");
        let on_b = emit_typescript_with_options(
            &canon,
            TypeScriptEmitOptions {
                zod: true,
                ..TypeScriptEmitOptions::default()
            },
        )
        .expect("emit zod=true (B)");

        assert_eq!(default_bundle, off_bundle);
        assert!(off_bundle.zod_ts.is_none());
        assert_eq!(on_a, on_b, "zod emission must be deterministic");

        // Base files MUST remain byte-identical across modes.
        assert_eq!(on_a.types_ts, off_bundle.types_ts);
        assert_eq!(on_a.parser_ts, off_bundle.parser_ts);
        assert_eq!(on_a.schemas_ts, off_bundle.schemas_ts);

        let zod_src = on_a
            .zod_ts
            .as_deref()
            .expect("zod_ts must be Some when zod=true");
        assert!(!zod_src.is_empty(), "cli.zod.ts must not be empty");
        assert!(
            !zod_src.contains("eval(") && !zod_src.contains("new Function"),
            "cli.zod.ts must not use dynamic code execution"
        );
        assert!(
            !zod_src.contains(": any") && !zod_src.contains("as any"),
            "cli.zod.ts must not use `any`"
        );
        assert!(
            zod_src.contains("z.strictObject("),
            "cli.zod.ts must use strictObject"
        );
        if fixture.contains("numeric-and-list") {
            assert!(
                zod_src.contains("z.int32()"),
                "cli.zod.ts must enforce 32-bit signed integers"
            );
        }
        assert!(
            zod_src.contains(".exactOptional()"),
            "cli.zod.ts must reject explicit undefined on optional fields"
        );
        for line in zod_src.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("import ") {
                assert!(
                    trimmed.contains("\"zod\"") || trimmed.contains("\"./"),
                    "cli.zod.ts has unexpected import: {line}"
                );
            }
        }
    }
}

#[test]
fn zod_matches_json_schema_differential_parity_on_corpus_and_edge_vectors() {
    let qw = load_canon("canon/positive/qw.canon.json");
    let qw_schemas = emit_schemas(&qw).expect("emit qw schemas");
    let qw_bundle = emit_typescript_with_options(
        &qw,
        TypeScriptEmitOptions {
            zod: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit qw zod");

    let num = load_canon("canon/positive/numeric-and-list.canon.json");
    let num_schemas = emit_schemas(&num).expect("emit num schemas");
    let num_bundle = emit_typescript_with_options(
        &num,
        TypeScriptEmitOptions {
            zod: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit num zod");

    // Compile JSON Schema validators in Rust for differential parity.
    let qw_inv_val = jsonschema::validator_for(&qw_schemas.invocation).expect("qw inv validator");
    let qw_install_val =
        jsonschema::validator_for(qw_schemas.commands.get("install").expect("install schema"))
            .expect("install validator");
    let qw_verify_val = jsonschema::validator_for(
        qw_schemas
            .commands
            .get("warpspace.verify")
            .expect("verify schema"),
    )
    .expect("verify validator");
    let qw_res_val =
        jsonschema::validator_for(&qw_schemas.results[0].schema).expect("result validator");

    let num_inv_val =
        jsonschema::validator_for(&num_schemas.invocation).expect("num inv validator");
    let num_calc_val =
        jsonschema::validator_for(num_schemas.commands.get("calc").expect("calc schema"))
            .expect("calc validator");

    // 1. Differential vectors for `qw` invocation + args.
    let qw_inv_vectors: Vec<(&str, Value, bool)> = vec![
        (
            "qw-install-valid-minimal",
            json!({
                "command": "install",
                "args": { "allowDirty": false, "quiet": false, "skipSync": false }
            }),
            true,
        ),
        (
            "qw-install-valid-manifestPos",
            json!({
                "command": "install",
                "args": { "allowDirty": true, "quiet": false, "skipSync": false, "manifestPos": "warp.toml" }
            }),
            true,
        ),
        (
            "qw-install-invalid-exclusive-group",
            json!({
                "command": "install",
                "args": {
                    "allowDirty": false,
                    "quiet": false,
                    "skipSync": false,
                    "manifestPos": "a.toml",
                    "manifestFlag": "b.toml"
                }
            }),
            false,
        ),
        (
            "qw-install-invalid-unknown-prop",
            json!({
                "command": "install",
                "args": { "allowDirty": false, "quiet": false, "skipSync": false, "extra": 1 }
            }),
            false,
        ),
        (
            "qw-install-invalid-null-optional",
            json!({
                "command": "install",
                "args": { "allowDirty": false, "quiet": false, "skipSync": false, "root": null }
            }),
            false,
        ),
        (
            "qw-verify-valid",
            json!({
                "command": "warpspace.verify",
                "args": { "mode": "FULL", "roots": ["/a"] }
            }),
            true,
        ),
        (
            "qw-verify-invalid-empty-list",
            json!({
                "command": "warpspace.verify",
                "args": { "mode": "FAST", "roots": [] }
            }),
            false,
        ),
        (
            "qw-verify-invalid-enum",
            json!({
                "command": "warpspace.verify",
                "args": { "mode": "SLOW", "roots": ["/a"] }
            }),
            false,
        ),
    ];

    for (id, payload, expected) in &qw_inv_vectors {
        assert_eq!(
            qw_inv_val.is_valid(payload),
            *expected,
            "jsonschema qw invocation mismatch for {id}"
        );
        let cmd = payload.get("command").and_then(Value::as_str).unwrap();
        let args = payload.get("args").unwrap();
        let cmd_val = if cmd == "install" {
            &qw_install_val
        } else {
            &qw_verify_val
        };
        assert_eq!(
            cmd_val.is_valid(args),
            *expected,
            "jsonschema qw command args mismatch for {id}"
        );
    }

    // 2. Differential vectors for `numeric-and-list`.
    let num_inv_vectors: Vec<(&str, Value, bool)> = vec![
        (
            "num-valid-bounds",
            json!({
                "command": "calc",
                "args": { "value": 0, "min": -2147483648, "max": 2147483647, "tags": ["a"] }
            }),
            true,
        ),
        (
            "num-invalid-int32-overflow",
            json!({
                "command": "calc",
                "args": { "value": 2147483648_i64, "min": -2147483648, "max": 2147483647 }
            }),
            false,
        ),
        (
            "num-invalid-int32-underflow",
            json!({
                "command": "calc",
                "args": { "value": -2147483649_i64, "min": -2147483648, "max": 2147483647 }
            }),
            false,
        ),
        (
            "num-invalid-float",
            json!({
                "command": "calc",
                "args": { "value": 1.5, "min": 0, "max": 1 }
            }),
            false,
        ),
        (
            "num-invalid-string-coercion",
            json!({
                "command": "calc",
                "args": { "value": "42", "min": 0, "max": 1 }
            }),
            false,
        ),
        (
            "num-invalid-empty-tags",
            json!({
                "command": "calc",
                "args": { "value": 1, "min": 0, "max": 1, "tags": [] }
            }),
            false,
        ),
    ];

    for (id, payload, expected) in &num_inv_vectors {
        assert_eq!(
            num_inv_val.is_valid(payload),
            *expected,
            "jsonschema num invocation mismatch for {id}"
        );
        assert_eq!(
            num_calc_val.is_valid(payload.get("args").unwrap()),
            *expected,
            "jsonschema num calc mismatch for {id}"
        );
    }

    // 3. Result payload vectors from corpus/cli-v1/payloads/qw-payloads.json.
    let payloads_doc = load_json("payloads/qw-payloads.json");
    let mut result_vectors: Vec<(String, Value, bool)> = Vec::new();
    for case in payloads_doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("cases array")
    {
        if case.get("target").and_then(Value::as_str) == Some("result:qw.install.result@1.0.0") {
            let id = case.get("id").and_then(Value::as_str).unwrap().to_owned();
            let valid = case.get("valid").and_then(Value::as_bool).unwrap();
            let payload = case.get("payload").cloned().unwrap();
            assert_eq!(
                qw_res_val.is_valid(&payload),
                valid,
                "jsonschema result mismatch for {id}"
            );
            result_vectors.push((id, payload, valid));
        }
    }
    assert_eq!(
        result_vectors.len(),
        2,
        "expected 2 result vectors in qw-payloads.json"
    );

    // Execute runtime Zod differential parity in bun & node if `zod` is available.
    let qw_dir = std::env::temp_dir().join(format!("wesley-cli-zod-qw-{}", std::process::id()));
    let _ = fs::remove_dir_all(&qw_dir);
    fs::create_dir_all(&qw_dir).expect("create qw temp dir");
    write_bundle_with_zod(&qw_dir, &qw_bundle);

    let num_dir = std::env::temp_dir().join(format!("wesley-cli-zod-num-{}", std::process::id()));
    let _ = fs::remove_dir_all(&num_dir);
    fs::create_dir_all(&num_dir).expect("create num temp dir");
    write_bundle_with_zod(&num_dir, &num_bundle);

    link_node_modules(&qw_dir);
    link_node_modules(&num_dir);

    {
        let qw_argv = load_json("argv/qw-argv.json");
        let qw_inv_json = serde_json::to_string(
            &qw_inv_vectors
                .iter()
                .map(|(id, p, v)| json!({ "id": id, "payload": p, "valid": v }))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let res_json = serde_json::to_string(
            &result_vectors
                .iter()
                .map(|(id, p, v)| json!({ "id": id, "payload": p, "valid": v }))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let qw_cases_json = serde_json::to_string(qw_argv.get("cases").unwrap()).unwrap();

        let qw_script = format!(
            r#"import assert from "node:assert/strict";
import {{ parseCli }} from "./cli.parser.ts";
import {{ commandArgSchemas, invocationSchema, resultSchemas }} from "./cli.zod.ts";

// 1. Every valid parsed invocation in qw-argv.json satisfies both invocationSchema and commandArgSchemas.
for (const c of {qw_cases_json}) {{
  if (c.outcome.kind === "invocation") {{
    const parsed = parseCli(c.argv);
    assert.equal(parsed.ok, true);
    const invRes = invocationSchema.safeParse(parsed.value.invocation);
    assert.equal(invRes.success, true, `invocationSchema failed for argv case ${{c.id}}`);
    const cmdSchema = commandArgSchemas[parsed.value.invocation.command];
    const cmdRes = cmdSchema.safeParse(parsed.value.invocation.args);
    assert.equal(cmdRes.success, true, `commandArgSchemas failed for argv case ${{c.id}}`);
  }}
}}

// 2. Differential parity on positive/negative invocation & arg vectors.
for (const vec of {qw_inv_json}) {{
  const invRes = invocationSchema.safeParse(vec.payload);
  assert.equal(invRes.success, vec.valid, `invocation parity mismatch for ${{vec.id}}`);
  const cmdSchema = commandArgSchemas[vec.payload.command];
  const cmdRes = cmdSchema.safeParse(vec.payload.args);
  assert.equal(cmdRes.success, vec.valid, `commandArgSchemas parity mismatch for ${{vec.id}}`);
}}

// 3. Explicit undefined on optional fields MUST be rejected, and hostile __proto__ MUST be rejected.
assert.equal(
  commandArgSchemas.install.safeParse({{
    allowDirty: false,
    quiet: false,
    skipSync: false,
    root: undefined,
  }}).success,
  false,
  "explicit undefined for optional field must be rejected"
);
assert.equal(
  commandArgSchemas.install.safeParse(
    JSON.parse('{{"allowDirty":false,"quiet":false,"skipSync":false,"__proto__":{{"admin":true}}}}')
  ).success,
  false,
  "hostile __proto__ key must be rejected"
);

// 4. Result payload parity from qw-payloads.json.
const installResultEntry = resultSchemas.find((r) => r.id === "qw.install.result");
assert.ok(installResultEntry, "qw.install.result entry must exist");
for (const vec of {res_json}) {{
  const res = installResultEntry.schema.safeParse(vec.payload);
  assert.equal(res.success, vec.valid, `result parity mismatch for ${{vec.id}}`);
}}
"#
        );
        run_js_harness(&qw_dir, "test_zod_qw.ts", &qw_script);

        let num_argv = load_json("argv/numeric-and-list-argv.json");
        let num_cases_json = serde_json::to_string(num_argv.get("cases").unwrap()).unwrap();
        let num_inv_json = serde_json::to_string(
            &num_inv_vectors
                .iter()
                .map(|(id, p, v)| json!({ "id": id, "payload": p, "valid": v }))
                .collect::<Vec<_>>(),
        )
        .unwrap();

        let num_script = format!(
            r#"import assert from "node:assert/strict";
import {{ parseCli }} from "./cli.parser.ts";
import {{ commandArgSchemas, invocationSchema }} from "./cli.zod.ts";

for (const c of {num_cases_json}) {{
  if (c.outcome.kind === "invocation") {{
    const parsed = parseCli(c.argv);
    assert.equal(parsed.ok, true);
    assert.equal(invocationSchema.safeParse(parsed.value.invocation).success, true, `inv failed ${{c.id}}`);
    assert.equal(commandArgSchemas.calc.safeParse(parsed.value.invocation.args).success, true, `calc failed ${{c.id}}`);
  }}
}}

for (const vec of {num_inv_json}) {{
  assert.equal(invocationSchema.safeParse(vec.payload).success, vec.valid, `num inv parity mismatch ${{vec.id}}`);
  assert.equal(commandArgSchemas.calc.safeParse(vec.payload.args).success, vec.valid, `num calc parity mismatch ${{vec.id}}`);
}}
"#
        );
        run_js_harness(&num_dir, "test_zod_num.ts", &num_script);
    }

    let _ = fs::remove_dir_all(&qw_dir);
    let _ = fs::remove_dir_all(&num_dir);
}

#[test]
fn emitted_zod_typechecks_under_strict_tsc() {
    let qw = load_canon("canon/positive/qw.canon.json");
    let qw_bundle = emit_typescript_with_options(
        &qw,
        TypeScriptEmitOptions {
            zod: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit qw");
    let num = load_canon("canon/positive/numeric-and-list.canon.json");
    let num_bundle = emit_typescript_with_options(
        &num,
        TypeScriptEmitOptions {
            zod: true,
            ..TypeScriptEmitOptions::default()
        },
    )
    .expect("emit num");

    let tsc_bin = resolve_tsc_bin();

    for (label, bundle, type_test_ts) in [
        (
            "qw",
            &qw_bundle,
            r#"import { z } from "zod";
import type {
  CliArgs,
  InstallArgs,
  InstallResult,
  VerifyArgs,
  VerifyMode,
} from "./cli.types.ts";
import {
  InstallArgsSchema,
  InstallResultSchema,
  VerifyArgsSchema,
  VerifyModeSchema,
  commandArgSchemas,
  invocationSchema,
  resultSchemas,
} from "./cli.zod.ts";

type AssertAssignable<To, _From extends To> = true;

const _verifyModeCheck: AssertAssignable<VerifyMode, z.infer<typeof VerifyModeSchema>> = true;
const _verifyModeReverse: AssertAssignable<z.infer<typeof VerifyModeSchema>, VerifyMode> = true;
const _installArgsCheck: AssertAssignable<InstallArgs, z.infer<typeof InstallArgsSchema>> = true;
const _verifyArgsCheck: AssertAssignable<VerifyArgs, z.infer<typeof VerifyArgsSchema>> = true;
const _installResultCheck: AssertAssignable<InstallResult, z.infer<typeof InstallResultSchema>> = true;
const _invocationCheck: AssertAssignable<CliArgs, z.infer<typeof invocationSchema>> = true;

const _install: InstallArgs = commandArgSchemas.install.parse({
  allowDirty: false,
  quiet: false,
  skipSync: false,
});
const _verify: VerifyArgs = commandArgSchemas["warpspace.verify"].parse({
  mode: "FULL",
  roots: ["/a"],
});
const _inv: CliArgs = invocationSchema.parse({
  command: "install",
  args: _install,
});
const _resultCount: number = resultSchemas.length;
void _verifyModeCheck;
void _verifyModeReverse;
void _installArgsCheck;
void _verifyArgsCheck;
void _installResultCheck;
void _invocationCheck;
void _verify;
void _inv;
void _resultCount;
"#,
        ),
        (
            "num",
            &num_bundle,
            r#"import { z } from "zod";
import type { CalcArgs, CliArgs } from "./cli.types.ts";
import { CalcArgsSchema, commandArgSchemas, invocationSchema } from "./cli.zod.ts";

type AssertAssignable<To, _From extends To> = true;

const _calcArgsCheck: AssertAssignable<CalcArgs, z.infer<typeof CalcArgsSchema>> = true;
const _invocationCheck: AssertAssignable<CliArgs, z.infer<typeof invocationSchema>> = true;

const _calc: CalcArgs = commandArgSchemas.calc.parse({
  value: 1,
  min: 0,
  max: 10,
});
const _inv: CliArgs = invocationSchema.parse({
  command: "calc",
  args: _calc,
});
void _calcArgsCheck;
void _invocationCheck;
void _inv;
"#,
        ),
    ] {
        let temp_dir =
            std::env::temp_dir().join(format!("wesley-cli-zod-tsc-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        write_bundle_with_zod(&temp_dir, bundle);
        link_node_modules(&temp_dir);
        fs::write(temp_dir.join("package.json"), "{\"type\":\"module\"}\n")
            .expect("write package.json");
        fs::write(temp_dir.join("test_zod_types.ts"), type_test_ts)
            .expect("write test_zod_types.ts");

        let out = Command::new(&tsc_bin)
            .args([
                "--noEmit",
                "--strict",
                "--noUncheckedIndexedAccess",
                "--exactOptionalPropertyTypes",
                "--target",
                "ES2022",
                "--module",
                "NodeNext",
                "--moduleResolution",
                "NodeNext",
                "--allowImportingTsExtensions",
                "cli.types.ts",
                "cli.zod.ts",
                "test_zod_types.ts",
            ])
            .current_dir(&temp_dir)
            .output()
            .unwrap_or_else(|err| panic!("failed to spawn tsc for {label}: {err}"));

        assert!(
            out.status.success(),
            "tsc failed for {label} (status={:?}):\nstdout:\n{}\nstderr:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
