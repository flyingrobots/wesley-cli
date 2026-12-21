# Changelog

All notable changes to `wesley-cli` are documented in this file.

## Unreleased

- Allowed `@cliCommand(emits: [...])` in `wesley-cli-lowering` to reference `@parley_vous_message` object types alongside `@cliResult` types, rejecting any type that carries both directives (`flyingrobots/wesley-cli#82`).
- Added unified `wesley-cli` executable in `crates/wesley-cli-bin` implementing `wesley-cli generate` and offline non-mutating `wesley-cli check` across `--target rust` and `--target typescript` (with `--parley-vous`, TypeScript-only `--zod` with fail-closed rejection on Rust, JSON Lines output with `schemas/message.json` and `--human`/`--humanize`, and offline `wesley_cli_typescript::check_dir`) while keeping `crates/wesley-cli` zero-dependency and `wesley-cli-rust` backward-compatible (`flyingrobots/wesley-cli#47`).
- Added `wesley-cli-rust` to generate standalone bindings for local commands. The generator emits a JSON source event by default. Use `--human` for raw Rust or `-o FILE` to write the module. The optional `--parley-vous` mode binds command effects and versioned result schemas to native writer declarations (`flyingrobots/wesley-cli#26`).

- CI now builds and tests the workspace, with the committed `Cargo.lock`, on the Rust version the manifests declare (`rust-version`, 1.88) in a "Minimum supported Rust" job, which fails unless that toolchain is the one in use. Until now no build or test had run on the declared minimum: the main job installed 1.88.0, `rust-toolchain.toml` overrode it, and that unused install is removed (`flyingrobots/wesley-cli#23`).
- Reworded the `wesley-cli` package description and crate documentation to say what the crate exports, the `wesley.cli.canon/v1` format identifier and the `cli/v1` profile identifier; both had called it a "semantic compiler family" (`flyingrobots/wesley-cli#21`).
- Renamed the workspace package `wesley-cli-family` to `wesley-cli`, and added a README note that `wesley-cli` is this extension while the Wesley compiler is `wesley-bin`; `wesley-cli` versions up to `0.4.0-alpha.2` on crates.io are old compiler releases (`flyingrobots/wesley-cli#18`).
- Corrected the README: TypeScript is the only target so far, the crate-name note names the implementation crates, and the package list now includes `wesley-cli-lowering` and no longer credits `wesley-cli` with lowering (`flyingrobots/wesley-cli#18`).
- Added deterministic provenance manifest emission (`cli.provenance.json`, `wesley.cli.typescript.provenance/v1`) and fail-closed atomic directory staging (`emit_to_dir`, `write_typescript_bundle_atomic`) in `wesley-cli-typescript` across all four generation modes (RFC 0001 §8.2, Gate G5, `flyingrobots/wesley-cli#7`, `Refs flyingrobots/wesley#1067`).
- Added optional `--parley-vous` adapter emitter (`cli.parley.ts`) in `wesley-cli-typescript` binding `ParseResult` and per-command `emits` schemas to `parley-vous/write` while keeping base files byte-identical (RFC 0001 §7.2, `flyingrobots/wesley-cli#6`, `Refs flyingrobots/wesley#1066`).
- Added optional `--zod` mode (`emit_typescript_with_options` / `cli.zod.ts`) to `wesley-cli-typescript` with strict noncoercing Zod v4 validators and differential parity against `cli.schemas.ts` (RFC 0001 §7.1, `flyingrobots/wesley-cli#5`, `Refs flyingrobots/wesley#1065`).
- Added `wesley-cli-typescript` crate implementing dependency-free ESM TypeScript base emission (`cli.types.ts`, `cli.parser.ts`, `cli.schemas.ts`) for `wesley.cli.canon/v1` contracts (RFC 0001 §4 & §6, `flyingrobots/wesley-cli#4`, `Refs flyingrobots/wesley#1064`).
- Added `wesley-cli-schema` crate implementing shared JSON Schema Draft 2020-12 emission for `wesley.cli.canon/v1` contracts (RFC 0001 §6.1, `flyingrobots/wesley-cli#3`).
- Publish language-neutral `cli/v1` conformance corpus under `corpus/cli-v1/` with Rust validation tests (`flyingrobots/wesley-cli#2`, `Refs flyingrobots/wesley#1062`).
- Added `wesley-cli-lowering` crate to lower Wesley L1 IR into validated `wesley.cli.canon/v1` artifacts under `cli/v1` (RFC 0001 §2.2, §3).
- Initialized `flyingrobots/wesley-cli` repository scaffold and Taskalisk issue templates.
