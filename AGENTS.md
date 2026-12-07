# AGENTS

Operating rules for AI agents and maintainers in `flyingrobots/wesley-cli`.

## Git

- Never amend, rebase, squash, or force-push. Fix a mistake with a new commit.
- Never push to `main` without explicit permission. Changes land through pull
  requests, merged with a merge commit.
- Every pull request names a GitHub issue: `Closes owner/repo#N` if it resolves
  the issue, `Refs owner/repo#N` if it only advances it.

## Architecture & authority

- Implements [RFC 0001 — Wesley CLI Canon](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md)
  and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md).
- `wesley.cli.canon/v1` wire types, strict decoder, and JCS fingerprint live in
  `wesley-cli-canon` (`flyingrobots/wesley`).
- `wesley-cli` owns semantic lowering from Wesley L1 IR, the language-neutral
  `cli/v1` conformance corpus, shared JSON Schema Draft 2020-12 emission, and
  native target backends (`wesley-cli-typescript`, etc.).
- Never parse GraphQL SDL a second time in `wesley-cli` or re-interpret L1
  directives inside target emitters.

## Working

- Write the test first and watch it fail (`RED`) before implementing (`GREEN`).
- Pending work is tracked with Taskalisk (`issue-dag/2` frontmatter). Run
  `taskalisk plan --human` to inspect the open frontier.
- Before finishing any change, run:
  `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
