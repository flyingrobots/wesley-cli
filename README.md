---
title: Wesley CLI
subtitle: Language-neutral CLI semantic compiler, conformance corpus, and native target emitters
summary: Overview of the Wesley CLI workspace crates, quick-start generate and check commands, and Rust and TypeScript emitter usage.
type: reference
audience: CLI authors, Wesley CLI consumers, and workspace maintainers
visibility: public
authors: [James Ross, Gemini 3.1 Pro]
created: 2026-12-07T01:48:08-08:00
updated: 2026-12-15T00:55:00-08:00
related: [docs/README.md, docs/topics/feature-matrix/README.md, docs/topics/consumer-migration/README.md, docs/adr/ADR-0002-unified-cli-generator.md, CONTRIBUTING.md, SECURITY.md]
---

# Wesley CLI

Wesley CLI is a language-neutral CLI semantic compiler, conformance corpus, and set of native target emitters over [Wesley](https://github.com/flyingrobots/wesley) L1 IR. It implements [RFC 0001 — Wesley CLI Canon](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md) and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md).

> [!IMPORTANT]
> Wesley CLI is a Wesley extension that compiles command-line parsers, typed argument and result modules, JSON Schemas, and optional Parley-vous bindings from Wesley schemas. The work happens in `wesley-cli-bin`, `wesley-cli-lowering`, `wesley-cli-schema`, `wesley-cli-rust` and `wesley-cli-typescript`. The `wesley-cli` crate itself only carries the shared format and profile identifiers.
>
> None of these crates is the Wesley compiler. The compiler, which installs the `wesley` executable, is the [`wesley-bin`](https://github.com/flyingrobots/wesley/tree/main/crates/wesley-bin) crate. Versions of `wesley-cli` up to `0.4.0-alpha.2` on crates.io are old releases of that compiler. Install the unified `wesley-cli` generator executable from `wesley-cli-bin`.

See the [documentation index](docs/README.md) and the [living feature matrix](docs/topics/feature-matrix/README.md) for verified capability status across every compiler layer and `wesley-cli-*` target.

## Packages

The workspace separates the zero-dependency identifier crate, the unified CLI executable, the shared lowering and JSON Schema layers, each native target emitter, the language-neutral conformance corpus, and an end-to-end acceptance fixture.

- `wesley-cli`: The `wesley.cli.canon/v1` format and `cli/v1` profile identifiers, and the conformance tests for `corpus/cli-v1/`.
- `wesley-cli-bin`: Unified `wesley-cli` executable providing `generate` and offline `check` across Rust and TypeScript targets.
- `wesley-cli-lowering`: Semantic lowering from Wesley L1 IR to validated `wesley.cli.canon/v1` artifacts.
- `wesley-cli-rust`: Full `cli/v1` Rust module generator supporting nested commands, typed positionals, flags, enums, lists, defaults, mutually exclusive groups, JSON Schema emission, provenance and offline stale checks, and optional native Parley-vous integration.
- `wesley-cli-schema`: Shared JSON Schema Draft 2020-12 emitter from `wesley.cli.canon/v1`.
- `wesley-cli-typescript`: Dependency-free ESM TypeScript emitter with optional `--zod` and `--parley-vous` modes, and provenance manifest emission.
- `corpus/cli-v1/`: Language-neutral `cli/v1` conformance vectors.
- [`examples/gh-wait/`](examples/gh-wait/gh-wait.graphql): End-to-end `gh-wait` acceptance fixture generating side-by-side Rust ([`examples/gh-wait/rust/`](examples/gh-wait/rust/cli.rs)) and TypeScript ([`examples/gh-wait/typescript/`](examples/gh-wait/typescript/cli.parser.ts)) outputs from one Wesley SDL with shared provenance, verified by `crates/wesley-cli/tests/gh_wait_examples.rs` and `crates/wesley-cli-rust/tests/native/tests/gh_wait_acceptance.rs`.

Consult the [living feature matrix](docs/topics/feature-matrix/README.md) for source-cited capability parity across every crate above.

## Generate and check with `wesley-cli`

The unified `wesley-cli` executable (packaged in `wesley-cli-bin`) lowers a Wesley GraphQL SDL schema once via `wesley-core` and `wesley-cli-lowering`, emits deterministic target files with `cli.provenance.json`, and verifies existing directories offline without mutating disk. Listing 1 shows the runnable workspace commands for generating and checking both Rust and TypeScript outputs from the `gh-wait` schema.

```sh
cargo run --locked -p wesley-cli-bin -- generate examples/gh-wait/gh-wait.graphql --target rust --parley-vous --out-dir target/gh-wait/rust
cargo run --locked -p wesley-cli-bin -- generate examples/gh-wait/gh-wait.graphql --target typescript --parley-vous --out-dir target/gh-wait/typescript
cargo run --locked -p wesley-cli-bin -- check examples/gh-wait/gh-wait.graphql --target rust --parley-vous --out-dir examples/gh-wait/rust
cargo run --locked -p wesley-cli-bin -- check examples/gh-wait/gh-wait.graphql --target typescript --parley-vous --out-dir examples/gh-wait/typescript
```

_Listing 1. Runnable commands that generate and verify Rust and TypeScript outputs from one Wesley schema using `wesley-cli`. Running `check` with identical target flags verifies committed outputs offline without writing to disk._

Pass `--zod` with `--target typescript` to also emit `cli.zod.ts` (`--target rust --zod` fails closed before any lowering or file I/O). Output is JSON Lines by default; pass `--human` or `--humanize` for prose, `--help` for usage, `--version` for the binary version, and `--schema` for the [unified CLI message schema](crates/wesley-cli-bin/schemas/message.json).

## Generate Rust bindings with the standalone `wesley-cli-rust` binary

The standalone `wesley-cli-rust` single-file binary remains supported for backward compatibility alongside `wesley-cli` (see [ADR 0002](docs/adr/ADR-0002-unified-cli-generator.md)). From the workspace root, Listing 2 runs the standalone generator on the [sample Wesley declaration](crates/wesley-cli-rust/tests/tool.graphql) in both standalone and `--parley-vous` modes and runs the crate test suite.

```sh
cargo run --locked -p wesley-cli-rust -- crates/wesley-cli-rust/tests/tool.graphql -o target/commands.rs
cargo run --locked -p wesley-cli-rust -- --parley-vous crates/wesley-cli-rust/tests/tool.graphql -o target/native.rs
cargo test --locked -p wesley-cli-rust
```

_Listing 2. Runnable commands that generate standalone and Parley-vous Rust modules with the legacy `wesley-cli-rust` binary and execute its tests. Both modes emit deterministic Rust modules from the same canonical model._

Without `-o`, stdout contains one JSON line with `"event":"source"`; decode the `source` field to recover the Rust module. Use `--human` or `--humanize` for raw Rust on stdout and prose diagnostics, or `-o FILE` to write raw Rust to disk with empty stdout. Errors go to stderr and exit non-zero; pass `--help` for usage or `--schema` for the [source, help, and diagnostic message format](crates/wesley-cli-rust/schemas/message.json).

### Use the generated Rust module

Generate into your application's `src/commands.rs` (or `src/cli.rs`) and declare `pub mod commands;`. The standalone output depends only on the Rust standard library and implements the full RFC 0001 `cli/v1` profile: nested commands, required/optional/variadic rest positionals, long and short flags, boolean switches, repeated list options, defaults, mutually exclusive groups, the `--` delimiter, strict `i32` parsing, and all 12 diagnostic codes. Table 1 summarizes the primary generated symbols.

| Symbol | Purpose |
| --- | --- |
| `parse(&[String]) -> ParseResult` (alias of `parse_cli`; also `parse_cli_os(&[OsString])`) | Parses `argv` after the executable name into `Result<CliAction, CliError>` |
| `CliAction` | Enum with `Command(CliArgs)`, `Help { command, text }`, and `Version { version }` variants |
| `CliArgs` | Typed enum carrying one strongly typed `*Args` struct variant per leaf command, plus `command_id()` |
| `CliError` and `CliDiagnostic` | Structured RFC 0001 parse failures with exact diagnostic code, token index, and message |
| `render_usage(Option<&str>) -> &'static str` | Renders deterministic root or command usage text |
| `lookup(&str) -> Option<&'static Command>` | Resolves one exact canonical command identifier from `COMMANDS` |
| `INVOCATION_SCHEMA_JSON`, `COMMAND_ARG_SCHEMAS`, `RESULT_SCHEMAS` | Embedded JSON Schema Draft 2020-12 constants plus `command_arg_schema` and `result_schema` lookups |

_Table 1. Primary symbols exported by every standalone `wesley-cli-rust` module. Applications match `CliAction` and read strongly typed fields directly without writing manual flag parsers._

The application owns command dispatch and I/O; consumers migrating from the older `3898e32e` prototype can follow the [Rust consumer migration guide](docs/topics/consumer-migration/README.md).

### Bind a native Parley-vous writer

On Unix, the `--parley-vous` output adds `serde_json` 1 and [Parley-vous at revision e540b32](https://github.com/flyingrobots/parley-vous/tree/e540b3217ae5bfba3bd0b7ad5826879e1b471ee4) with Rust 1.100 or later, while the generator crate itself has no Parley-vous dependency and keeps its Rust 1.88 minimum. Run `cargo test --locked --manifest-path crates/wesley-cli-rust/tests/native/Cargo.toml` to verify the generated module against the pinned adapter workspace.

Use `strip_writer_flags(&[String])` to extract writer-owned flags (`--human`, `--humanize`, `--dry-run`, `--schema`) before `--` while leaving the base `cli/v1` parser untouched, or call `run_with_adapter` to dispatch resolved `CliArgs` through `Adapter::run` with automatic `startup.failed` exit-code 3 handling. Build single-command or full-tool declarations with `Command::declaration`, `Command::declaration_with_policy` (supplying `CommandPolicy` and optional retention), or `tool_declaration`, passing `parley_vous_result_schema` (or a custom callback returning a JSON Schema with `/properties/_schema/const` matching each `ResultRef`) and either `commands::lifecycle()` or `commands::summary(record)` for resultless commands.

Missing or mismatched schemas, altered command metadata, and summaries that replace or reuse any canonical result ID return `None`. The generated code validates result identity while the Parley-vous writer enforces its own declaration and schema constraints.

### Check regeneration

Verify generated modules against schema drift either offline with `wesley-cli check` (for directory outputs containing `cli.provenance.json`) or programmatically in a Rust test. In-process tests can compare committed files against `wesley_cli_rust::generate(sdl, Target::Standalone)`, `wesley_cli_rust::generate(sdl, Target::ParleyVous)`, `wesley_cli_rust::emit(&canon, target)`, or `wesley_cli_rust::check_dir`.

Both standalone and Parley-vous modes embed the same canonical `FINGERPRINT` and `COMMANDS` table, keeping drift checks deterministic across targets.

## License

Wesley CLI is licensed under the Apache License, Version 2.0. Review [LICENSE](LICENSE) and [NOTICE](NOTICE) for full terms and attribution notices.
