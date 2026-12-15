---
title: "ADR 0002: Unified wesley-cli executable ownership boundary"
subtitle: Crate placement, CLI contract, crates.io coexistence, and wesley-cli-rust compatibility
summary: Evaluates where the unified wesley-cli generate and check executable should live, recommends a dedicated crates/wesley-cli-bin crate, and defines the compatibility plan for crates.io 0.5.0-alpha.1 and wesley-cli-rust.
type: decision
audience: wesley-cli maintainers and contributors implementing the unified CLI generator
visibility: public
status: accepted
authors: [James Ross, Gemini 3.1 Pro]
created: 2026-12-14T09:15:00-08:00
updated: 2026-12-15T00:55:00-08:00
related: [flyingrobots/wesley-cli#32, flyingrobots/wesley-cli#20, flyingrobots/wesley-cli#43, flyingrobots/wesley-cli#47, ../README.md, ../../README.md, ../../Cargo.toml]
---

# ADR 0002: Unified `wesley-cli` executable ownership boundary

> [!NOTE]
> This decision record was **accepted** in `flyingrobots/wesley-cli#59` (resolving `flyingrobots/wesley-cli#32`) and implemented by adding `crates/wesley-cli-bin` in `flyingrobots/wesley-cli#76` (resolving `flyingrobots/wesley-cli#47`). The body below preserves the decision rationale as evaluated at commit `d1b0b5e`.

## Table of contents

This document opens with the decision summary and recommendation, then details the current workspace layout, the three architectural options, the `crates.io` naming overlap, the unified CLI contract, and the `wesley-cli-rust` compatibility plan before closing with appendices.

1. [Executive summary](#executive-summary)
2. [Context and current workspace state](#context-and-current-workspace-state)
3. [Options considered](#options-considered)
4. [Compatibility with crates.io 0.5.0-alpha.1](#compatibility-with-cratesio-050-alpha1)
5. [Unified CLI contract and target flags](#unified-cli-contract-and-target-flags)
6. [Coexistence with wesley-cli-rust](#coexistence-with-wesley-cli-rust)
7. [Decision and consequences](#decision-and-consequences)
8. [Appendices](#appendices)

Jump directly to [Executive summary](#executive-summary) for the option comparison and recommendation, or to [Decision and consequences](#decision-and-consequences) for the implementation checklist that unblocks `flyingrobots/wesley-cli#47`.

## Executive summary

We recommend **Option B**: create a dedicated workspace crate `crates/wesley-cli-bin` that publishes the `wesley-cli` executable (`[[bin]] name = "wesley-cli"`), while keeping `crates/wesley-cli` as a zero-dependency identifier and conformance-corpus crate and retaining `wesley-cli-rust`'s standalone binary as a deprecated compatibility surface during the `0.x` alpha series. Table 1 compares all three options across compile footprint, `crates.io` safety, and user experience.

| Option | Crate placement | Pros | Cons | Remarks |
| --- | --- | --- | --- | --- |
| Option A | `[[bin]] name = "wesley-cli"` in `crates/wesley-cli` | `cargo install wesley-cli` eventually installs the binary directly; no sixth workspace crate | Pulls `wesley-core`, lowering, schema, Rust, and TypeScript crates into `wesley-cli` (or breaks plain `cargo install` if gated off by default); collides with historical `0.0.2`..`0.4.0-alpha.2` `wesley-cli` compiler releases on `crates.io` until a stable `0.5.0` ships | Reverses the minimal-crate contract clarified in `flyingrobots/wesley-cli#21` |
| Option B (Recommended) | Dedicated `crates/wesley-cli-bin` shipping `[[bin]] name = "wesley-cli"` | Keeps `crates/wesley-cli` at zero runtime dependencies; mirrors `flyingrobots/wesley`'s `wesley-bin` -> `wesley` pattern; eliminates the `cargo install` overlap with old `0.2.0` compiler releases on `crates.io`; isolates CLI-only dependencies | Adds a sixth workspace crate; users run `cargo install wesley-cli-bin` instead of `cargo install wesley-cli` | Cleanest boundary before `0.5.0-alpha.1` publication (`flyingrobots/wesley-cli#20`) |
| Option C | Per-target binaries (`wesley-cli-rust`, plus a new `wesley-cli-typescript` binary) with no unified binary | Narrowest dependency graph per target; zero cross-target coupling | Fails the unified `wesley-cli generate` / `check` UX in `flyingrobots/wesley-cli#47`; duplicates CLI parsing, diagnostics, and stale-check logic across every target crate | Does not scale as additional target emitters are added |

_Table 1. Comparison of executable ownership options for the unified `wesley-cli` generator. Option B preserves `crates/wesley-cli` as a zero-dependency library while avoiding the historical `crates.io` install trap._

Option B aligns this repository with the parent `flyingrobots/wesley` convention (`wesley-bin` installs `wesley`), protects library consumers from transitive compiler and emitter dependencies, and prevents `cargo install` from silently installing the obsolete `0.2.0` Wesley compiler. Maintainer approval of this ADR unblocks `flyingrobots/wesley-cli#47`.

## Context and current workspace state

As of commit `d1b0b5e` on `main`, the workspace in [Cargo.toml](../../Cargo.toml) contains five crates with asymmetric executable surfaces: `wesley-cli` is a zero-dependency identifier library, `wesley-cli-typescript` is library-only, and `wesley-cli-rust` ships its own standalone binary. Figure 1 shows the current workspace dependency graph alongside the proposed `wesley-cli-bin` boundary.

```mermaid
flowchart LR
    subgraph Current["Current workspace (d1b0b5e)"]
        WCLI["wesley-cli (lib only, 0 deps)"]
        LOW["wesley-cli-lowering (lib)"]
        SCH["wesley-cli-schema (lib)"]
        RUST["wesley-cli-rust (lib + bin)"]
        TS["wesley-cli-typescript (lib only)"]
        RUST --> LOW
        TS --> SCH
    end

    subgraph Proposed["Proposed Option B addition"]
        BIN["wesley-cli-bin (bin: wesley-cli)"]
        BIN --> LOW
        BIN --> RUST
        BIN --> TS
    end
```

_Figure 1. Workspace crate relationships at commit `d1b0b5e` compared with the proposed `wesley-cli-bin` addition. Putting the binary in `wesley-cli-bin` leaves `wesley-cli` untouched as a zero-dependency crate._

Table 2 inventories every workspace member verified from the current manifests ([Cargo.toml](../../Cargo.toml), [crates/wesley-cli/Cargo.toml](../../crates/wesley-cli/Cargo.toml), [crates/wesley-cli-lowering/Cargo.toml](../../crates/wesley-cli-lowering/Cargo.toml), [crates/wesley-cli-schema/Cargo.toml](../../crates/wesley-cli-schema/Cargo.toml), [crates/wesley-cli-rust/Cargo.toml](../../crates/wesley-cli-rust/Cargo.toml), and [crates/wesley-cli-typescript/Cargo.toml](../../crates/wesley-cli-typescript/Cargo.toml)).

| Crate | Current version | Artifacts | Runtime dependencies | Role today |
| --- | --- | --- | --- | --- |
| `wesley-cli` | `0.1.0-alpha.1` | Library only | None (`[dev-dependencies]` only) | Exports `CANON_FORMAT_V1` and `CLI_PROFILE_V1`; runs `corpus/cli-v1/` conformance tests |
| `wesley-cli-lowering` | `0.1.0-alpha.1` | Library only | `serde_json`, `thiserror`, `wesley-cli-canon`, `wesley-ir` | Lowers Wesley L1 IR into validated `wesley.cli.canon/v1` artifacts |
| `wesley-cli-schema` | `0.1.0-alpha.1` | Library only | `serde_json`, `thiserror`, `wesley-cli-canon` | Emits shared JSON Schema Draft 2020-12 documents |
| `wesley-cli-rust` | `0.1.0-alpha.1` | Library + `wesley-cli-rust` binary | `serde_json`, `tempfile`, `thiserror`, `wesley-cli-canon`, `wesley-cli-lowering`, `wesley-core` | Generates single-file Rust bindings (`Target::Standalone`, `Target::ParleyVous`) |
| `wesley-cli-typescript` | `0.1.0-alpha.1` | Library only | `hex`, `serde`, `serde_json`, `sha2`, `thiserror`, `wesley-cli-canon`, `wesley-cli-schema` | Generates ESM TypeScript bundles with optional `--zod`, `--parley-vous`, and `cli.provenance.json` |

_Table 2. Workspace crate inventory at commit `d1b0b5e`. Only `wesley-cli-rust` currently provides an executable, and `wesley-cli` has zero runtime dependencies._

Two architectural constraints from [AGENTS.md](../../AGENTS.md) and RFC 0001[^1] govern any binary design: `wesley-cli` must never parse GraphQL SDL a second time, and target emitters must never re-interpret L1 directives. A unified executable therefore sits _above_ `wesley-core` (SDL -> L1 IR), `wesley-cli-lowering` (L1 IR -> `CanonV1`), and the target emitter libraries (`wesley-cli-rust` and `wesley-cli-typescript`), passing one validated `CanonV1` artifact to the chosen backend.

## Options considered

Three crate-ownership options are viable before the first `crates.io` release; each trades compile footprint, install ergonomics, and crate count differently. The subsections below evaluate each option against the workspace constraints and downstream consumer impact.

### Option A: Add `[[bin]] name = "wesley-cli"` to `crates/wesley-cli`

Adding a binary target directly to `crates/wesley-cli` gives the workspace one flagship package whose crate name matches its executable name, but it couples the lightweight identifier library to the full compiler and emitter dependency tree.

Under Option A, `crates/wesley-cli/Cargo.toml` would declare `[[bin]] name = "wesley-cli"` and add runtime dependencies on `wesley-core`, `wesley-cli-lowering`, `wesley-cli-schema`, `wesley-cli-rust`, `wesley-cli-typescript`, and any CLI argument-parsing crate. Cargo allows gating binary dependencies behind an optional feature and `required-features = ["cli"]`, yet that creates an unavoidable dilemma: if `cli` is enabled in `default` features so `cargo install wesley-cli` works without flags, every library consumer that depends on `wesley-cli` without `default-features = false` compiles the entire lowering and multi-target emitter graph; if `cli` is omitted from `default`, plain `cargo install wesley-cli` fails unless users remember `--features cli`. Option A also reverses the package scope settled in `flyingrobots/wesley-cli#21` and documented in [README.md](../../README.md), where `wesley-cli` was explicitly narrowed to format and profile identifiers.

Option A maximizes name familiarity once a stable `0.5.0` exists, at the cost of library bloat and an awkward `crates.io` transition window.

### Option B: Create a dedicated `crates/wesley-cli-bin` crate (Recommended)

Creating a dedicated binary crate `crates/wesley-cli-bin` that ships `[[bin]] name = "wesley-cli"` separates executable orchestration from library contracts and follows the exact naming convention already established by `flyingrobots/wesley`.

In `flyingrobots/wesley`, the compiler executable `wesley` is packaged in `wesley-bin` rather than in a core library crate, as noted in [README.md](../../README.md). Applying the same split here keeps `crates/wesley-cli` at zero runtime dependencies, keeps `crates/wesley-cli-lowering`, `crates/wesley-cli-schema`, `crates/wesley-cli-rust`, and `crates/wesley-cli-typescript` focused on library emission, and confines CLI argument parsing, exit-code mapping, and directory orchestration to `crates/wesley-cli-bin`. Library crates never pull in CLI dependencies, and `crates/wesley-cli-bin` never has to protect a library API surface with feature flags. Because `wesley-cli-bin` is a new crate name on `crates.io`, `cargo install wesley-cli-bin` cannot collide with the historical `0.0.2`..`0.4.0-alpha.2` `wesley-cli` releases.

Option B adds one workspace member (`crates/wesley-cli-bin`) and asks users to install `wesley-cli-bin` to obtain the `wesley-cli` binary, which is consistent with `cargo install wesley-bin` -> `wesley`.

### Option C: Keep per-target binaries only

Shipping separate binaries per target (`wesley-cli-rust`, a new `wesley-cli-typescript` binary, and future per-target executables) avoids a multi-target binary altogether, but fragments the user and CI experience.

With Option C, repositories that generate both Rust and TypeScript clients from one Wesley schema must install multiple executables, learn distinct flag vocabularies (for example, `wesley-cli-rust`'s single-file `-o FILE` versus TypeScript's directory bundle `--out-dir DIR`), and run separate stale-generation checks. Every new target backend would have to re-implement SDL loading, argument parsing, `--out-dir` staging, `check` exit codes, and diagnostics, directly contradicting the unified `wesley-cli generate` / `wesley-cli check` workflow scoped in `flyingrobots/wesley-cli#47`.

Option C minimizes per-binary dependencies at an unacceptable cost in UX consistency and maintenance duplication.

## Compatibility with `crates.io` `0.5.0-alpha.1`

The `crates.io` registry cannot rename or delete published crates, and the `wesley-cli` crate name currently holds 12 historical releases (`0.0.2` through `0.4.0-alpha.2`) of the old Wesley compiler binary (`flyingrobots/wesley-cli#20`)[^3]. That history directly affects what happens when a user runs `cargo install`.

Table 3 traces the exact `cargo install` behavior for both Option A and Option B during the `0.5.0-alpha.1` prerelease period and after a future stable `0.5.0` release.

| Command | Option A (`[[bin]]` in `wesley-cli`) | Option B (`[[bin]]` in `wesley-cli-bin`) |
| --- | --- | --- |
| `cargo install wesley-cli` (while only `0.5.0-alpha.1` is published) | Installs `0.2.0` (the old Wesley compiler `wesley` binary!) because Cargo selects the highest non-prerelease version | Installs `0.2.0` if run by mistake, because `wesley-cli` is not the install command; docs never instruct users to run `cargo install wesley-cli` |
| `cargo install wesley-cli --version 0.5.0-alpha.1` | Installs the new `wesley-cli` executable | Fails cleanly with "no bin target" once `0.5.0-alpha.1` is published, preventing silent installation of the old compiler |
| `cargo install wesley-cli-bin --version <ver>` (prerelease) or `cargo install wesley-cli-bin` (stable) | Not applicable | Always installs the new `wesley-cli` executable; zero historical versions exist under `wesley-cli-bin` |
| Coexistence with `cargo install wesley-bin` | Both install cleanly (`wesley` and `wesley-cli` have distinct binary names) | Both install cleanly (`wesley` and `wesley-cli` have distinct binary names) |

_Table 3. Effect of the historical `wesley-cli` releases (`0.0.2`..`0.4.0-alpha.2`) on `cargo install`. Option B eliminates the prerelease footgun where plain `cargo install` silently installs the obsolete `0.2.0` Wesley compiler._

Two details remain invariant under Option B and `flyingrobots/wesley-cli#20`: first, `crates/wesley-cli` still publishes at `0.5.0-alpha.1` (above `0.4.0-alpha.2`) as decided by the maintainer on 2026-12-10, so `crates.io` displays the current crate description and README rather than the obsolete compiler metadata; second, the installed executable name `wesley-cli` never collides on `$PATH` with `wesley` from `wesley-bin`.

## Unified CLI contract and target flags

Regardless of whether the binary lives in `crates/wesley-cli-bin` (recommended) or `crates/wesley-cli`, `flyingrobots/wesley-cli#47` requires one deterministic command-line contract covering generation and read-only staleness checks across Rust and TypeScript targets. Listing 1 shows the proposed command synopsis (illustrative; not yet implemented).

```text
wesley-cli generate <SCHEMA.graphql> --target <rust|typescript> [--parley-vous] [--zod] --out-dir <DIR>
wesley-cli check    <SCHEMA.graphql> --target <rust|typescript> [--parley-vous] [--zod] --out-dir <DIR>
```

_Listing 1. Illustrative synopsis for the unified `wesley-cli` executable to be implemented in `flyingrobots/wesley-cli#47`._

Table 4 defines the flag matrix, fail-closed validation rules, and subcommand semantics that `wesley-cli-bin` enforces before touching the filesystem.

| Flag or subcommand | Rust target (`--target rust`) | TypeScript target (`--target typescript`) | Semantics and failure rule |
| --- | --- | --- | --- |
| `generate` | Supported | Supported | Lowers `<SCHEMA.graphql>` once via `wesley-core` + `wesley-cli-lowering`, emits deterministic target files plus provenance manifest atomically into `--out-dir` without leaving partial files on error |
| `check` | Supported (builds on `flyingrobots/wesley-cli#43`) | Supported | Re-generates in memory and compares against `--out-dir`; exits `0` when fresh, exits non-zero on stale, missing, or tampered files, and never mutates `--out-dir` |
| `--parley-vous` | Supported (`Target::ParleyVous`) | Supported (`TypeScriptEmitOptions.parley_vous = true`) | Enables Parley-vous adapter emission for the selected target |
| `--zod` | **Rejected (fail-closed)** | Supported (`TypeScriptEmitOptions.zod = true`) | Passing `--target rust --zod` exits non-zero with a clear diagnostic before any lowering or file I/O |
| `--out-dir <DIR>` | Required | Required | Destination directory for generated files and provenance manifest; unrelated files in a non-empty directory must not be silently clobbered |

_Table 4. Target flag matrix and fail-closed rules for the unified `wesley-cli` executable. Invalid combinations such as `--target rust --zod` fail before any filesystem operation._

Keeping the subcommand and flag contract identical across `generate` and `check` lets CI pipelines verify generated artifacts by replacing `generate` with `check` using the exact same arguments.

## Coexistence with `wesley-cli-rust`

`crates/wesley-cli-rust` already ships a working, tested binary ([crates/wesley-cli-rust/src/main.rs](../../crates/wesley-cli-rust/src/main.rs)) whose single-file and JSON-event contract is documented in [README.md](../../README.md) and validated against [crates/wesley-cli-rust/schemas/message.json](../../crates/wesley-cli-rust/schemas/message.json). Breaking or removing that binary before the unified CLI lands would regress existing workflows.

The recommended compatibility strategy uses a three-phase transition so downstream callers are never broken silently:

1. **Preserve the `wesley-cli-rust` binary unchanged while `#47` is implemented.** The existing single-file CLI (`wesley-cli-rust [--parley-vous] INPUT.graphql [-o FILE] [--human|--humanize] | --help | --schema`) continues to pass all existing tests, and `wesley-cli-bin` calls `wesley_cli_rust` as a library crate (`emit_to_dir` / `check_dir` after `flyingrobots/wesley-cli#43`).
2. **Mark the standalone `wesley-cli-rust` binary deprecated once `wesley-cli-bin` ships.** Update [README.md](../../README.md) and `wesley-cli-rust --help` (human output only, keeping the JSON `wesley-cli-rust.message` schema on stdout 100% backward compatible) to recommend `wesley-cli generate <schema> --target rust --out-dir <dir>` and `wesley-cli check`.
3. **Evaluate removal of the `wesley-cli-rust` `[[bin]]` target at a future pre-1.0 minor boundary.** Remove `crates/wesley-cli-rust/src/main.rs` only after downstream consumers have migrated to `wesley-cli` (`wesley-cli-bin`), leaving `wesley-cli-rust` as a pure library crate symmetrical with `wesley-cli-typescript`.

This phased approach keeps every existing command and JSON message contract intact while converging all documentation and multi-target usage onto `wesley-cli`.

## Decision and consequences

Pending human maintainer sign-off on this ADR, we adopt **Option B**: the unified `wesley-cli` executable will live in a new workspace crate `crates/wesley-cli-bin` shipping `[[bin]] name = "wesley-cli"`, while `crates/wesley-cli` remains a zero-dependency library crate and `wesley-cli-rust`'s binary follows the three-phase deprecation plan above.

Table 5 summarizes the concrete consequences and follow-up actions once this ADR is accepted and merged by a human maintainer.

| Area | Consequence / action | Owner issue |
| --- | --- | --- |
| Workspace layout | Add `crates/wesley-cli-bin` to `[workspace].members` in [Cargo.toml](../../Cargo.toml) with `[[bin]] name = "wesley-cli"` | `flyingrobots/wesley-cli#47` |
| `crates/wesley-cli` | Remains library-only with zero runtime dependencies; publishes at `0.5.0-alpha.1` on `crates.io` | `flyingrobots/wesley-cli#20` |
| `crates/wesley-cli-rust` | Keeps library API + existing binary intact during `#47`; adds deprecation pointer in docs and `--help` after `#47` lands | `flyingrobots/wesley-cli#47` |
| Release & install docs | Document `cargo install wesley-cli-bin` (installing `wesley-cli`) alongside `cargo install wesley-bin` (installing `wesley`) | `flyingrobots/wesley-cli#20`, `flyingrobots/wesley-cli#47` |
| Reversibility | Easily reversible before `0.5.0-alpha.1` / `wesley-cli-bin` `crates.io` publication; costly to change crate and binary names after publication | Maintainer review of `#32` |

_Table 5. Follow-up actions and reversibility boundary once ADR 0002 is accepted. The decision is cheap to revise before the first `crates.io` release and hard to reverse afterward._

If the maintainer instead prefers `cargo install wesley-cli` over `cargo install wesley-cli-bin` and accepts the compile-footprint and prerelease-version trade-offs of Option A, this draft should be revised to select Option A before merging `#32` and starting `#47`.

## Appendices

The appendices define terms used in this decision record, note prior art in the parent Wesley repository, cite authoritative sources, and record how this draft was produced.

### Glossary

Table 6 defines the domain and packaging terms used throughout this ADR.

| Term | Meaning |
| --- | --- |
| `CanonV1` | The validated, language-neutral canonical CLI IR (`wesley.cli.canon/v1`) produced by `wesley-cli-lowering` and consumed by target emitters |
| Fail-closed | Rejecting unsupported or ambiguous inputs with a non-zero exit code before mutating any output files |
| L1 IR | Wesley's level-1 intermediate representation produced by `wesley-core` from a GraphQL SDL schema |
| Provenance manifest | A deterministic JSON manifest (such as `cli.provenance.json`) recording generated files, target modes, and canonical fingerprints for stale-generation checks |
| `wesley-bin` | The crate in `flyingrobots/wesley` that installs the `wesley` compiler executable |
| `wesley-cli-bin` | The proposed crate in `flyingrobots/wesley-cli` that installs the unified `wesley-cli` generator executable |

_Table 6. Glossary of terms used in ADR 0002._

Every term above matches the naming in [README.md](../../README.md), [Cargo.toml](../../Cargo.toml), and RFC 0001[^1].

### Prior art

The parent repository `flyingrobots/wesley` already solved the same library-versus-executable separation problem by placing its compiler binary in `crates/wesley-bin` (installing `wesley`) rather than bundling it into `wesley-core` or `wesley-ir`[^2]. Adopting `crates/wesley-cli-bin` (installing `wesley-cli`) reuses that exact mental model so operators who already know `cargo install wesley-bin` immediately recognize `cargo install wesley-cli-bin`.

### References

The factual claims in this ADR rest on the repository files checked at commit `d1b0b5e` and the three references below.

[^1]: J. Ross, "RFC 0001 — Wesley CLI Canon," _flyingrobots/wesley_, 2026. [Online]. Available: <https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md>. Supports the `wesley.cli.canon/v1` architecture, single-parse lowering rule, and unified generator goals.
[^2]: J. Ross, "ADR 0001 — Adopt Wesley CLI Canon," _flyingrobots/wesley_, 2026. [Online]. Available: <https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md>. Supports the repository ownership split between `flyingrobots/wesley` (`wesley-bin`, `wesley-cli-canon`) and `flyingrobots/wesley-cli`.
[^3]: J. Ross, "Prepare the workspace crates for their first crates.io release (flyingrobots/wesley-cli#20)," _GitHub Issues_, 2026-12-10. [Online]. Available: <https://github.com/flyingrobots/wesley-cli/issues/20>. Supports the 12 historical `wesley-cli` releases (`0.0.2`..`0.4.0-alpha.2`), the `0.2.0` plain `cargo install` behavior, and the `0.5.0-alpha.1` version decision.

Every repository path and Cargo dependency cited in this document was verified directly against the workspace at commit `d1b0b5e`.

### Colophon

This ADR was originally authored on 2026-12-14 by Gemini 3.1 Pro (Antigravity) for maintainer James Ross against `flyingrobots/wesley-cli` commit `d1b0b5e` (`flyingrobots/wesley-cli#32`), accepted and merged in PR `#59`, and implemented in PR `#76` (`flyingrobots/wesley-cli#47`). Its status and metadata were updated on 2026-12-15 by Gemini 3.1 Pro (Antigravity) to reflect acceptance (`wide-md --check` clean, `markdownlint-cli2` clean, house YAML frontmatter, captioned figures/tables/listings, unwrapped paragraphs). Human editorial review of the 2026-12-15 status update is pending.
