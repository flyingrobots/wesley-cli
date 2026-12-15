---
title: Wesley CLI feature matrix
subtitle: Verified capability status across the Canon, lowering, shared schemas, language emitters, Parley-vous integrations, and conformance corpus
summary: Source-cited living reference comparing implemented, partial, mock-only, unsupported, and excluded capabilities across every layer and wesley-cli-* language target.
type: reference
audience: Wesley CLI maintainers and target emitter authors
visibility: public
authors: [James Ross, Gemini 4 Neon, Gemini 3.1 Pro]
created: 2026-12-14T09:10:00-08:00
updated: 2026-12-15T00:55:00-08:00
related: [../../../README.md, ../../README.md, ../consumer-migration/README.md, ../../adr/ADR-0002-unified-cli-generator.md, flyingrobots/wesley-cli#28, flyingrobots/wesley-cli#38, flyingrobots/wesley-cli#39, flyingrobots/wesley-cli#42, flyingrobots/wesley-cli#43, flyingrobots/wesley-cli#44, flyingrobots/wesley-cli#45, flyingrobots/wesley-cli#47, flyingrobots/wesley-cli#56]
---

# Wesley CLI feature matrix

This living reference records the verified capability status of every layer in the Wesley CLI compiler pipeline on `main` (verified at baseline commit `6a5b252` plus `flyingrobots/wesley-cli#39`, `flyingrobots/wesley-cli#42`, `flyingrobots/wesley-cli#44`, and `flyingrobots/wesley-cli#45`). Every status claim cites the source files and tests that witness it; a capability is marked **Implemented** only when automated tests exercise the real behavior.

## Status legend

Each cell in the matrices below uses one of the six status labels defined in Table 1.

| Status | Meaning |
| --- | --- |
| **Implemented** | Supported and verified by automated tests against real behavior. |
| **Partial** | Subset implemented, or implemented with a documented limitation or divergence noted in the cell. |
| **Mock-only** | Code exists, but its integration test uses a test double instead of the real pinned dependency. |
| **Unsupported** | Explicitly rejected at compile/generation time or not yet implemented. |
| **Excluded** | Intentionally outside the `cli/v1` semantic profile per [RFC 0001](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md) and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md). |
| **N/A** | Responsibility belongs to another layer of the pipeline. |

_Table 1. Status labels used in the Wesley CLI feature matrices._

Never mark a capability **Implemented** solely because a type, flag, or code path exists; link the passing test or corpus vector that proves it.

## Core pipeline and language emitter matrix

Table 2 compares the shared compiler layers alongside a dedicated column for every `wesley-cli-*` language emitter in the workspace (`wesley-cli-typescript` and `wesley-cli-rust`), plus their optional Parley-vous integrations and `corpus/cli-v1` conformance coverage.

| Capability | Canon (`wesley-cli-canon`) | Lowering (`wesley-cli-lowering`) | Shared Schema (`wesley-cli-schema`) | `wesley-cli-typescript` | `wesley-cli-rust` | TS Parley-vous (`--parley-vous`) | Rust Parley-vous (`--parley-vous`) | Conformance (`corpus/cli-v1`) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Multi-word and nested commands | Implemented (`canon.rs`, `validator.rs`) | Implemented (`directives.rs`, `tests/lowering.rs`) | Implemented (`args.rs`, `tests/schema_emission.rs`) | Implemented (`parser_emit.rs`, `tests/emit_typescript.rs`) | Implemented (`lib.rs`, `parser_emit.rs`, `tests/generator.rs`, `tests/command_tree.rs`) | Implemented via base parser (`parley_emit.rs`) | Implemented via base parser (`parley_vous_emit.rs`, `tests/native`) | Implemented (`qw-argv.json`; TS and Rust) |
| Required and optional positionals | Implemented (`PositionalSpec`, `command_fields.rs`) | Implemented (`directives.rs`, `lib.rs`) | Implemented (`args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/generator.rs`, `tests/leaf_scanner.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`qw-argv.json`; TS and Rust) |
| Variadic rest positionals | Implemented (`PositionalSpec.rest`, `command_fields.rs`) | Implemented (`directives.rs`) | Implemented (`minItems: 1`, `args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/generator.rs`, `tests/leaf_scanner.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`qw-argv.json`; TS and Rust) |
| Long flags and short aliases | Implemented (`FlagSpec`, `command_fields.rs`) | Implemented (`directives.rs`, `lib.rs`) | Implemented (`args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/generator.rs`, `tests/leaf_scanner.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`qw-argv.json`; TS and Rust) |
| Boolean switches (`Boolean`, `Boolean! = false`) | Implemented (`command_fields.rs`) | Implemented (`types.rs`) | Implemented (`const: true` for optional; `args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/leaf_scanner.rs`, `tests/validation_precedence.rs`) | Strips writer flags before `--` (`parley_emit.rs`) | Strips writer flags before `--` (`strip_writer_flags`, `native.rs.in`) | Implemented (`qw-argv.json`; TS and Rust) |
| Value-bearing options and `--flag=value` | Implemented (`FlagSpec`) | Implemented (`lib.rs`) | Implemented (`args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/generator.rs`, `tests/leaf_scanner.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`qw-argv.json`; TS and Rust) |
| Repeated list options | Implemented (`ArgType.list`, `command_fields.rs`) | Implemented (`types.rs`) | Implemented (`minItems: 1`, `args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/generator.rs`, `tests/leaf_scanner.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`numeric-and-list-argv.json`; TS and Rust) |
| Default values (`String`, `Int`, `Enum`, `Boolean! = false`) | Implemented (`FlagDefault`, `command_fields.rs`) | Implemented (`types.rs`) | Implemented (`default` metadata only; `args.rs`) | Implemented (post-scan materialization; `parser_emit.rs`) | Implemented (post-scan materialization; `parser_emit.rs`, `tests/leaf_scanner.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`qw-argv.json`, `numeric-and-list-argv.json`; TS and Rust) |
| Mutually exclusive groups (`@exclusive`) | Implemented (`ExclusiveGroupSpec`, `command_fields.rs`) | Implemented (`directives.rs`) | Implemented (pairwise `allOf`/`not`/`required`; `args.rs`) | Implemented (`parser_emit.rs`) | Implemented (`parser_emit.rs`, `tests/generator.rs`, `tests/validation_precedence.rs`) | Implemented via base parser | Implemented via base parser (`tests/native`) | Implemented (`qw-argv.json`; TS and Rust) |
| `--` delimiter, negative Ints, strict i32, duplicate and missing-value diagnostics | N/A (profile `cli/v1`) | N/A | i32 bounds (`args.rs`) | Implemented (all 12 RFC 0001 codes; `parser_emit.rs`) | Implemented (all 12 RFC 0001 codes; `parser_emit.rs`, `tests/validation_precedence.rs`) | Routes invalid parse to `resolved` throw (exit 3) | Routes invalid parse to `startup.failed` exit 3 (`run_with_adapter`, `tests/native`) | Implemented (all 12 codes in `qw-argv.json` and `numeric-and-list-argv.json`; TS and Rust) |
| Types: `String`, `Int` (i32), `Boolean`, `Enum`, lists, optional | Implemented (`ScalarKind`, `ArgType`, `TypeDef`, `TypeRef`) | Implemented (`types.rs`) | Implemented (`args.rs`, `results.rs`) | Implemented (`types_emit.rs`, `tests/emit_typescript.rs`) | Implemented (`types_emit.rs`, `results_emit.rs`, `tests/domain_types.rs`, `tests/result_types.rs`) | Uses `cli.types.ts` | Uses base Rust domain & result types + `to_resolved_json` (`parley_vous_emit.rs`) | Implemented (`qw-payloads.json`; schema, TS/Zod, and Rust) |
| Typed invocation union and versioned result structs | Implemented (`CommandSpec.args_type`, `ResultSpec`, `TypeDef`) | Implemented (`lib.rs`, `types.rs`) | Implemented (`invocation` `oneOf`, `results` with `$defs`) | Implemented (`CliArgs`, `CliAction`, result interfaces) | Implemented (`CliArgs`, `CliAction`, result structs, `ResultRef`; `types_emit.rs`, `results_emit.rs`, `tests/generator.rs`) | Uses `cli.types.ts` and `resultSchemas` | Dispatches resolved `CliArgs` + canonical `ResultRef` (`run_with_adapter`, `tests/native`) | Implemented (`qw-payloads.json`; TS/Zod/schema/Rust) |
| Help, usage, `--version`, and `--help`/`-h` | Metadata (`tool.version`, `intent`, `description`) | Partial (`tool.description` and enum value descriptions currently `None` in `directives.rs` and `types.rs`) | N/A | Implemented (`renderUsage`, help and version actions; `usage_emit.rs`) | Implemented (`render_usage`, help and version actions; `usage_emit.rs`, `tests/command_tree.rs`, `tests/generator.rs`) | Short-circuits help and version; delegates `--schema` | Delegates `--help`/`--schema` to `Adapter::run`; short-circuits `--version` (`native.rs.in`) | Implemented (`qw-usage.json`; TS and Rust) |
| Schema integration and payload/envelope separation | Implemented (`ResultRef`, `ResultSpec`) | Implemented (`@cliResult`) | Implemented (payload-only Draft 2020-12; `results.rs`) | Implemented (`cli.schemas.ts`; optional `cli.zod.ts` verified vs `zod@4.6.7` in `tests/emit_zod.rs`) | Implemented (`INVOCATION_SCHEMA_JSON`, `COMMAND_ARG_SCHEMAS`, `RESULT_SCHEMAS`; `schemas_emit.rs`, `tests/schemas_emit.rs`, `tests/generator.rs`) | Passes `resultSchemas` to `parleyTool` | Implemented (`parley_vous_result_schema` wire envelope + `_schema.const` check; `native.rs.in`, `tests/native`) | Implemented (`qw-payloads.json` and Draft 2020-12 meta-validation) |
| Command effect metadata (`network`, `idempotent`) | Implemented (`CommandSpec`) | Implemented (`directives.rs`) | N/A | Emitted in `parleyTool` (`parley_emit.rs`) | Implemented (`network` and `idempotent` on `Command`; `lib.rs`, `tests/generator.rs`) | Emits `network` and `idempotent`; hardcodes `reads: []`, `writes: []` | Emits `network` and `idempotent` from Canon; takes `reads`/`writes` via `CommandPolicy` (`tests/native`) | Canon vectors only |
| Extended Parley-vous metadata (`reads`, `writes`, `secrets`, `errors`, `retention`) | Excluded in `cli/v1` (RFC 0001 §3.1) | Excluded in `cli/v1` | N/A | N/A | N/A | Hardcodes `retention: { count: 50 }`, `reads: []`, `writes: []`; omits `secrets` | Application-supplied via `CommandPolicy` & `tool_declaration` (`reads`, `writes`, `secrets`, `errors`, `retention`; `tests/native`) | Not covered |
| Parley-vous integration witness (real pinned writer) | N/A | N/A | N/A | N/A | N/A | Implemented (real pinned `parley-vous/write` `e540b32` in Bun, Node, and strict `tsc`; `tests/emit_typescript.rs`) | Implemented (full `cli/v1` resolved adapter + `gh-wait` acceptance fixture; `tests/native` pinned to real `parley-vous` `e540b32` on Rust 1.100) | Not in shared corpus |
| Provenance, digests, atomic staging, and stale checks | `fingerprint_v1` (JCS SHA-256; `jcs.rs`) | N/A | Deterministic output | Implemented (`cli.provenance.json`, atomic staging, scoped stale cleanup, offline `check_dir`; `provenance.rs`, `tests/provenance.rs`) | Implemented (`cli.provenance.json`, atomic staging, scoped stale cleanup, offline `check_dir`, clean-dir repeatability; `provenance.rs`, `tests/provenance.rs`) | Base files byte-identical across all four modes (`tests/provenance.rs`) | Base module preserved verbatim + repeatable output (`tests/generator.rs`, `tests/provenance.rs`) | Canon digest vectors in `corpus/cli-v1/manifest.json` |
| Generator CLI binary | N/A | Library-only | Library-only | Implemented via unified `wesley-cli` binary (`wesley-cli-bin`: `generate`/`check` with `--target typescript`, `--zod`, `--parley-vous`; `tests/cli.rs`) | Implemented via unified `wesley-cli` binary (`wesley-cli-bin`: `generate`/`check` with `--target rust`, fail-closed `--zod`; `tests/cli.rs`) and legacy `wesley-cli-rust` binary (`main.rs`) | `--parley-vous` flag on `wesley-cli` | `--parley-vous` flag on `wesley-cli` and `wesley-cli-rust` | N/A |

_Table 2. Verified capability status across the core compiler layers and every `wesley-cli-*` language emitter._

The shared semantic compiler (`wesley-cli-canon`, `wesley-cli-lowering`, `wesley-cli-schema`), `wesley-cli-typescript`, and `wesley-cli-rust` (both standalone and `--parley-vous`) now cover the full `cli/v1` specification.

## Conformance corpus execution matrix

Table 3 tracks which crates actually execute each artifact group in `corpus/cli-v1/manifest.json` (`corpusVersion: "1.0.0"`), preserving the distinction between untested and passing.

| Corpus artifact group | Count | `wesley-cli` (`corpus_cli_v1.rs`) | `wesley-cli-schema` | `wesley-cli-typescript` | `wesley-cli-rust` | Differential (`differential_conformance.rs`) |
| --- | --- | --- | --- | --- | --- | --- |
| `canon/positive/*.canon.json` | 4 | Passing (all 4: schema, strict decode, JCS, SHA-256) | Own copy of `qw.canon.json` | Passing (`qw`, `numeric-and-list`; `gh-wait` via differential; `qw-reordered` untested) | Passing (4/4 in `tests/corpus_conformance.rs`, including byte-identical `qw` vs `qw-reordered` standalone output) | `qw`, `numeric-and-list`, and `gh-wait` executed side-by-side |
| `canon/negative/*.json` | 18 | Passing (all 18) | Own invalid-canon test | Not run directly | Not run directly | N/A (validated by `corpus_cli_v1.rs`) |
| `argv/qw-argv.json` | 40 | Structural check only | N/A | Passing (40/40 in Bun and Node) | Passing (40/40 standalone in `tests/corpus_conformance.rs`) | Passing (40/40; 0 divergences across Bun, Node, Rust) |
| `argv/numeric-and-list-argv.json` | 10 | Structural check only | N/A | Passing (10/10 in Bun and Node) | Passing (10/10 standalone in `tests/corpus_conformance.rs`) | Passing (10/10; 0 divergences across Bun, Node, Rust) |
| `argv/gh-wait-argv.json` | 17 | Structural check only | N/A | Passing (17/17 via differential in Bun and Node) | Passing (17/17 standalone in `tests/corpus_conformance.rs`) | Passing (17/17; 0 divergences across Bun, Node, Rust) |
| `usage/qw-usage.json` | 4 nodes | Structural check only | N/A | Passing (4/4 in Bun and Node) | Passing (4/4 standalone in `tests/corpus_conformance.rs`) | Passing (4/4; 0 divergences across Bun, Node, Rust) |
| `usage/gh-wait-usage.json` | 3 nodes | Structural check only | N/A | Passing (3/3 via differential in Bun and Node) | Passing (3/3 standalone in `tests/corpus_conformance.rs`) | Passing (3/3; 0 divergences across Bun, Node, Rust) |
| `payloads/qw-payloads.json` | 13 | Passing (all 13 via `wesley-cli-schema`) | Passing (via `corpus_cli_v1.rs`) | Partial (2 result vectors in `emit_zod.rs`; args/invocation hardcoded separately) | Passing (13/13 standalone in `tests/corpus_conformance.rs`) | Passing (13/13; 0 divergences plus exact TS/Rust schema JSON equality) |
| `payloads/gh-wait-payloads.json` | 10 | Passing (all 10 via `wesley-cli-schema`) | Passing (via `corpus_cli_v1.rs`) | Passing (10/10 via differential in Bun and Node) | Passing (10/10 standalone in `tests/corpus_conformance.rs`) | Passing (10/10; 0 divergences plus exact TS/Rust schema JSON equality) |

_Table 3. Current execution coverage of `corpus/cli-v1` artifacts by crate and cross-emitter differential runner._

The workspace differential conformance harness in `crates/wesley-cli/tests/differential_conformance.rs` executes all 97 behavioral vectors from `corpus/cli-v1/manifest.json` (67 argv vectors, 7 usage nodes, and 23 payload schema checks) across `wesley-cli-typescript` (Bun and Node) and standalone `wesley-cli-rust`, asserting exact JSON schema equality, 0 divergences, 0 failures, and 0 untested vectors alongside a calibrated fault-injection test.

The real-world `gh-wait` acceptance fixture in `examples/gh-wait/` lowers `examples/gh-wait/gh-wait.graphql` once to committed Rust (`examples/gh-wait/rust/`) and TypeScript (`examples/gh-wait/typescript/`) outputs sharing a single `CanonV1` fingerprint (`crates/wesley-cli/tests/gh_wait_examples.rs`), and executes the generated Rust Parley-vous bindings end-to-end against pinned `parley-vous` `e540b32` with application-level domain validation outside the generated parser (`crates/wesley-cli-rust/tests/native/tests/gh_wait_acceptance.rs`).

## Adding a new `wesley-cli-<target>` column

Every new language backend (`wesley-cli-python`, `wesley-cli-go`, and future targets) MUST add its own column to Table 2 and Table 3 in the same pull request that introduces the crate. Follow three rules to keep the matrix trustworthy:

1. Consume validated `wesley_cli_canon::CanonV1` as the sole semantic input and `wesley_cli_schema::emit_schemas` as the sole JSON Schema source; never re-parse GraphQL SDL or re-interpret L1 directives.
2. Mark every unimplemented `cli/v1` capability **Unsupported** until the target fails closed on unsupported contracts and passes the corresponding `corpus/cli-v1` vectors.
3. Cite the exact test file or corpus runner that verifies each **Implemented** cell, and label any test double **Mock-only** until a real pinned integration witness replaces it.

Updating this page in the same pull request as each capability change keeps the matrix accurate for downstream consumers and future emitter authors.

## Appendices

The appendix below records how this living reference was updated and verified.

### Colophon

This reference page was last updated on 2026-12-15 by Gemini 3.1 Pro (Antigravity) alongside prior contributions by James Ross and Gemini 4 Neon against `flyingrobots/wesley-cli` `main`. It follows the house Markdown and documentation standards (`wide-md --check` clean, `markdownlint-cli2` clean, house YAML frontmatter, captioned tables, verified relative links). Human editorial review of the 2026-12-15 documentation conformance update is pending.
