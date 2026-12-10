# HOLMES report: bs-wesley-cli-pr19-r1 (triage, plain voice)

Role: Holmes, sole investigator. Source inspection only; nothing was built or run.

## Reading and execution basis

- Read: `git diff a535c73..98cbdcc` (all five changed files), workspace `Cargo.toml`, each member `Cargo.toml`, `crates/wesley-cli/src/lib.rs`, the corpus test file names, `.github/workflows/ci.yml`, `crates/wesley-cli-lowering/src/lib.rs` (signature only), repo-wide grep for `wesley-cli-family`.
- Queried (read-only): crates.io API for `wesley-cli`, `wesley-bin`, `wesley-cli-lowering`, `wesley-cli-schema`, `wesley-cli-typescript`, `wesley-cli-canon`, `wesley-cli-family`; GitHub API for `flyingrobots/wesley` crate list and `crates/wesley-bin/Cargo.toml`; `gh pr view 19` for state and check status.
- Not executed: no cargo build, test, clippy or fmt. PR comments and bot comments not read. Checkout state was not changed.
- Head confirmed: PR head OID is `98cbdcc8a99f2c797f24201b15ddb75dc56b6141`, matching the sealed head.

## Claims

**H-C-1** The workspace package formerly `wesley-cli-family` is now `wesley-cli`, with no stale references left.
Assessment: SUPPORTED. Basis: SOURCE. `crates/wesley-cli/Cargo.toml` name is `wesley-cli`; `Cargo.lock` has `wesley-cli` with the same dependency set; the only remaining occurrence of `wesley-cli-family` is the CHANGELOG sentence describing the rename. Limit: lockfile consistency with a real `cargo` resolve not executed. The lock edit is a reorder plus rename and looks consistent.

**H-C-2** `wesley-cli` versions up to `0.4.0-alpha.2` on crates.io are old releases of the Wesley compiler.
Assessment: SUPPORTED. Basis: SOURCE (API output). crates.io `wesley-cli` max version is `0.4.0-alpha.2`; description "Wesley native CLI"; repository `https://github.com/flyingrobots/wesley`. The `wesley-bin` crate in that repo has version `0.4.0-alpha.2`, description "Wesley native CLI", and `[[bin]] name = "wesley"`. Same description, same version, same repository: the crates.io crate is the compiler published under the former name. Inference: that `wesley-bin` is the renamed successor is inferred from matching metadata; no rename statement was read. Limit: crates.io `wesley-cli` has no versions above `0.4.0-alpha.2` today, so "up to" is true now and does not misstate it.

**H-C-3** The Wesley compiler "installs the `wesley` executable" and is the `wesley-bin` crate, linked at `.../crates/wesley-bin`.
Assessment: SUPPORTED. Basis: SOURCE. The link target exists (`crates/wesley-bin` listed in `flyingrobots/wesley` contents, with `README.md`). Note `wesley-bin` does not exist on crates.io (API returns "does not exist"). The README says "is the `wesley-bin` crate" with a GitHub link only and does not say it is published; no false claim, but a reader cannot `cargo install wesley-bin` from crates.io. See H-F-1.

**H-C-4** TypeScript is the only target today; other languages are planned.
Assessment: SUPPORTED. Basis: SOURCE. Workspace has exactly one emitter crate (`wesley-cli-typescript`); no other language crates.

**H-C-5** The work happens in `wesley-cli-lowering`, `wesley-cli-schema` and `wesley-cli-typescript`; the `wesley-cli` crate "only carries the shared format and profile identifiers."
Assessment: SUPPORTED. Basis: SOURCE. `crates/wesley-cli/src/lib.rs` contains only the two constants and a constants test. All other dependencies of `wesley-cli` are dev-dependencies.

**H-C-6** Package list: `wesley-cli` provides the format and profile identifiers "and the conformance tests for `corpus/cli-v1/`".
Assessment: SUPPORTED. Basis: SOURCE. `crates/wesley-cli/tests/corpus_cli_v1.rs` exists and `corpus/cli-v1/` exists with `argv`, `canon`, `manifest.json`, `payloads`, `schemas`, `usage`.

**H-C-7** `wesley-cli-lowering` does semantic lowering from L1 IR to validated `wesley.cli.canon/v1`.
Assessment: SUPPORTED. Basis: SOURCE. `pub fn lower_ir(ir) -> Result<CanonV1, LoweringError>`; crate description matches. "Validated" is not checked against the function body (UNRESOLVED at that detail, low weight).

**H-C-8** `wesley-cli-typescript` has optional `--zod` and `--parley-vous` modes and provenance manifest emission.
Assessment: SUPPORTED. Basis: SOURCE. `src/provenance.rs` and `tests/provenance.rs`, `tests/emit_zod.rs` exist; CHANGELOG entries for the same features pre-exist on the base branch.

**H-C-9** The four README package entries cover every workspace member, and `corpus/cli-v1/` link-by-path exists.
Assessment: SUPPORTED. Basis: SOURCE. Members: `wesley-cli`, `wesley-cli-lowering`, `wesley-cli-schema`, `wesley-cli-typescript`; all four have entries.

**H-C-10** The new tests are correct against their stated contracts (README alert names every implementation crate; package list names every workspace package; `wesley-cli` entry does not mention lowering).
Assessment: SUPPORTED. Basis: SOURCE/INFERENCE. Walked the helper logic against the current files:
- `workspace_packages` parses `"crates/<dir>",` lines from the root manifest and reads the first `name = "` line of each member manifest. All four members end with `",` (including the last). Each member's `[package]` begins with `name = "..."`. Result is the four names.
- `package_list` takes `- ` lines between `## Packages` and the next `## `. Entry check is `- \`<pkg>\`:` prefix; all four entries match.
- `important_alert` takes lines after `> [!IMPORTANT]` while they start with `>`. The alert contains `wesley-cli-lowering`, `wesley-cli-schema`, `wesley-cli-typescript` in backticks. Passes.
- Lowering check is a case-insensitive substring on the `wesley-cli` entry; current text does not contain "lowering". Passes.
Limit: not executed. Mutation calibration not performed. The tests are string and layout checks of the README, so they do not verify prose truth (for example the TypeScript-only claim or the crates.io claim). That is a limit of coverage, not a defect.

**H-C-11** The change leaves the default branch building, testing, linting and passing docs checks.
Assessment: UNRESOLVED for local execution (triage forbids it); partially corroborated. Basis: SOURCE + REPORTED. CI workflow runs `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`. `gh pr view` reports the `rust` check SUCCESS at the sealed head (REPORTED, not executed by me). Source reading of the new test file finds no obvious clippy hazards under the workspace lints (no casts, no `unwrap`, no wildcard imports, has `//!` doc for `missing_docs`). No docs check exists in the workflow.

## Findings

**H-F-1** README directs readers to `wesley-bin` as the compiler, but `wesley-bin` is not on crates.io
- Related claims: H-C-2, H-C-3. Status: CONFIRMED (fact); consequence is a hypothesis. Basis: SOURCE (API output).
- Impact: reader of the crates.io page for `wesley-cli` or the README → looks for `wesley-bin` on crates.io or tries `cargo install wesley-bin` → fails; they have no published path to the current compiler stated. The README alert never claims it is published, so no false statement.
- Severity: LOW. Prevalence: UNKNOWN. Origin: INTRODUCED (new text). Intentionality: UNKNOWN. Disclosure: UNDISCLOSED (README is silent on how to install it).
- Disposition: FOLLOW_UP. Decision relevance: does not violate the acceptance criteria (every claim is true); optional wording, e.g. state that `wesley-bin` is built from the Wesley repository and is not yet on crates.io, if that is the case.
- Next check: confirm with the maintainer whether `wesley-bin` is to be published.

**H-F-2** Stale description text in the renamed crate
- Related: H-C-5. Status: CONFIRMED. Basis: SOURCE. `crates/wesley-cli/Cargo.toml` description and `src/lib.rs` crate doc still read "External CLI semantic compiler family over Wesley L1 IR (RFC 0001)". Under the new README, `wesley-cli` carries only identifiers and tests, so a crates.io page for this crate (if ever published) would read as the full compiler. Same audience as H-F-1 (crates.io page readers).
- Severity: LOW. Origin: PRE_EXISTING text, EXPOSED by this rename and the narrowed README. Intentionality: UNKNOWN. Disclosure: UNDISCLOSED.
- Disposition: FOLLOW_UP. Decision relevance: the acceptance criterion covers claims "the change adds"; this is old text, so it does not block. Next check: ask whether the crate is to be published; the crate has no `publish = false`.

**H-F-3** Publishing hazard of the new name (informational)
- Status: HYPOTHESIS. Basis: INFERENCE. The workspace crate is now named `wesley-cli`, identical to an existing crates.io crate (the old compiler). No `publish = false` in `crates/wesley-cli/Cargo.toml`. Publishing it would need crate ownership on that name and would put a new version line (`0.1.0-alpha.1`, lower than `0.4.0-alpha.2`) beside the old compiler releases. Nothing in this PR publishes. The CHANGELOG and README already describe this collision.
- Severity: INFORMATIONAL. Disposition: ACCEPTED/FOLLOW_UP at the maintainer's choice. Not relevant to merge.

Minor observation, not a finding: README line "native target emitters" (plural) predates this change and sits beside the TypeScript-only note; the accompanying alert resolves it.

## Coverage limits

- No builds, tests, clippy or fmt executed; CI result is REPORTED only.
- crates.io checked by API only; no download of crate contents to compare `wesley-cli@0.4.0-alpha.2` source with `wesley-bin`. The compiler-lineage claim rests on matching metadata.
- Did not verify the body of `lower_ir` for "validated", nor the TypeScript emitter's modes beyond file presence.
- No mutation calibration of the new tests.
- Wording and Markdown form of the README and CHANGELOG were not judged against the global documentation standards.

## Next checks (if the front office wants them)

1. Download `wesley-cli@0.4.0-alpha.2` from crates.io and compare its `Cargo.toml` and source to `wesley-bin` (confirms H-C-2 beyond metadata).
2. Run `cargo test -p wesley-cli --test readme_packages` and the full CI trio locally, plus one mutation (remove an alert crate name) to confirm the test goes red.
3. Maintainer answer on H-F-1 and H-F-2 (publication plans).

## Summary assessment (not a decision)

All checked documentation claims are SUPPORTED at the sealed head; linked target exists. Three findings, none above LOW, none REQUIRED_REPAIR. Default-branch health is supported only by the reported CI result.
