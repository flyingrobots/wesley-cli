# Wesley CLI

> [!IMPORTANT]
> Wesley CLI is a Wesley extension that compiles command-line parsers from Wesley schemas. It generates TypeScript parsers and Rust bindings for local commands. The work happens in `wesley-cli-bin`, `wesley-cli-lowering`, `wesley-cli-schema`, `wesley-cli-rust` and `wesley-cli-typescript`. The `wesley-cli` crate itself only carries the shared format and profile identifiers.
>
> None of these crates is the Wesley compiler. The compiler, which installs the `wesley` executable, is the [`wesley-bin`](https://github.com/flyingrobots/wesley/tree/main/crates/wesley-bin) crate. Versions of `wesley-cli` up to `0.4.0-alpha.2` on crates.io are old releases of that compiler. Install the unified `wesley-cli` generator executable from `wesley-cli-bin`.

A language-neutral CLI semantic compiler, conformance corpus and native target emitters over [Wesley](https://github.com/flyingrobots/wesley) L1 IR.

Implements [RFC 0001 — Wesley CLI Canon](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md) and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md). See the [living feature matrix](docs/topics/feature-matrix/README.md) for verified capability status across every compiler layer and `wesley-cli-*` target.

## Packages

- `wesley-cli`: The `wesley.cli.canon/v1` format and `cli/v1` profile identifiers, and the conformance tests for `corpus/cli-v1/`.
- `wesley-cli-bin`: Unified `wesley-cli` executable providing `generate` and offline `check` across Rust and TypeScript targets.
- `wesley-cli-lowering`: Semantic lowering from Wesley L1 IR to validated `wesley.cli.canon/v1` artifacts.
- `wesley-cli-rust`: Rust module generator for local, single-word commands, with optional native Parley-vous declarations.
- `wesley-cli-schema`: Shared JSON Schema Draft 2020-12 emitter from `wesley.cli.canon/v1`.
- `wesley-cli-typescript`: Dependency-free ESM TypeScript emitter with optional `--zod` and `--parley-vous` modes, and provenance manifest emission.
- `corpus/cli-v1/`: Language-neutral `cli/v1` conformance vectors.
- [`examples/gh-wait/`](examples/gh-wait/gh-wait.graphql): End-to-end `gh-wait` acceptance fixture generating side-by-side Rust ([`examples/gh-wait/rust/`](examples/gh-wait/rust/cli.rs)) and TypeScript ([`examples/gh-wait/typescript/`](examples/gh-wait/typescript/cli.parser.ts)) outputs from one Wesley SDL with shared provenance, verified by `crates/wesley-cli/tests/gh_wait_examples.rs` and `crates/wesley-cli-rust/tests/native/tests/gh_wait_acceptance.rs`.

## Generate and check with `wesley-cli`

The unified `wesley-cli` executable (packaged in `wesley-cli-bin`) lowers a Wesley GraphQL SDL schema once via `wesley-core` and `wesley-cli-lowering`, emits deterministic target files with `cli.provenance.json`, and verifies existing directories offline without mutating disk.

```sh
cargo run --locked -p wesley-cli-bin -- generate examples/gh-wait/gh-wait.graphql --target rust --parley-vous --out-dir target/gh-wait/rust
cargo run --locked -p wesley-cli-bin -- generate examples/gh-wait/gh-wait.graphql --target typescript --parley-vous --out-dir target/gh-wait/typescript
cargo run --locked -p wesley-cli-bin -- check examples/gh-wait/gh-wait.graphql --target rust --parley-vous --out-dir examples/gh-wait/rust
cargo run --locked -p wesley-cli-bin -- check examples/gh-wait/gh-wait.graphql --target typescript --parley-vous --out-dir examples/gh-wait/typescript
```

_Listing 1. Generate and check Rust and TypeScript outputs from one Wesley schema using the unified `wesley-cli` executable._

Pass `--zod` with `--target typescript` to also emit `cli.zod.ts` (`--target rust --zod` fails closed before any lowering or file I/O). Output is JSON Lines by default (use `--human` or `--humanize` for prose, `--help` for usage, `--version` for the binary version, and `--schema` for the [message schema](crates/wesley-cli-bin/schemas/message.json)).

## Generate Rust bindings (standalone `wesley-cli-rust` binary)

The standalone `wesley-cli-rust` single-file binary remains supported for backward compatibility alongside `wesley-cli`. From the workspace root, run the generator on the [sample Wesley declaration](crates/wesley-cli-rust/tests/tool.graphql). The first command writes a standalone Rust module. The second adds native Parley-vous support.

```sh
cargo run --locked -p wesley-cli-rust -- crates/wesley-cli-rust/tests/tool.graphql -o target/commands.rs
cargo run --locked -p wesley-cli-rust -- --parley-vous crates/wesley-cli-rust/tests/tool.graphql -o target/native.rs
cargo test --locked -p wesley-cli-rust
```

_Listing 2. Generate both modules with the standalone `wesley-cli-rust` binary and run its tests._

Without `-o`, stdout contains one JSON line with `"event":"source"`. Decode the `source` field to recover the Rust module. Use `--human` or `--humanize` for raw Rust on stdout and prose diagnostics. With `-o FILE`, the generator writes raw Rust to the file and leaves stdout empty. Errors go to stderr and cause an unsuccessful exit. Use `--help` for usage or `--schema` for the [source, help and diagnostic message format](crates/wesley-cli-rust/schemas/message.json).

### Use the module

Generate into your application's `src/commands.rs` and declare `pub mod commands;`. The standalone output needs only the standard library. Pass the arguments after the executable name to `commands::parse(&args)`. It returns the selected command and a human-output boolean, or `None` for unsupported input. Use `commands::lookup(name)` for exact name matching during discovery. The application owns discovery, dispatch and I/O.

Generation accepts local, single-word commands with no operands and at most one switch, `--human` declared as `Boolean! = false` with no short alias. On commands that declare the switch, `--humanize` is an alias and repeated switches are idempotent. The generator rejects network access, multi-word paths, positionals, exclusive groups and other flags.

### Bind a native writer

On Unix, the native output needs `serde_json` 1 and [Parley-vous at revision e540b32](https://github.com/flyingrobots/parley-vous/tree/e540b3217ae5bfba3bd0b7ad5826879e1b471ee4) with Rust 1.100 or later. The generator itself has no Parley-vous dependency.

Run `cargo test --locked --manifest-path crates/wesley-cli-rust/tests/native/Cargo.toml` to compile the generated module against the pinned adapter. The fixture uses a separate workspace so the generator keeps its Rust 1.88 minimum.

Call `command.declaration(reads, writes, commands::lifecycle(), schema)` on the selected command. Supply read and write paths as slices of strings. The callback receives each versioned `ResultRef` and returns `Some(serde_json::Value)` containing its JSON Schema. Each schema must set `/properties/_schema/const` to the exact object with that result's `id` and `version`. The writer owns the `parley-vous.` namespace.

For a command without canonical results, `commands::summary(record)` can replace `commands::lifecycle()` with one private `DeclaredType` and its matching schema. Missing or mismatched schemas, altered commands and summaries that replace or reuse any command’s result ID return `None`. Pass the resulting `ToolDeclaration` to `Adapter::run` or serialize it for a bridge with custom streams. The application supplies the handler and writer configuration. The generated code checks result identity. The writer separately enforces its declaration and schema constraints.

### Check regeneration

Rerun the same command after changing the declaration. Compare the file with `wesley_cli_rust::generate(sdl, Target::Standalone)` or `Target::ParleyVous` in a drift test. For an existing canonical model use `wesley_cli_rust::emit(&canon, target)`. Both modes include the same canonical `FINGERPRINT` and command table.

## License

Apache-2.0 — see [LICENSE](LICENSE) and [NOTICE](NOTICE).
