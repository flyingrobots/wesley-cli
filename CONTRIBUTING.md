---
title: Contributing to Wesley CLI
subtitle: Taskalisk issue workflow, RED-to-GREEN development, and workspace verification
summary: Explains how contributors pick tasks from the Taskalisk frontier, open draft pull requests, and run required Rust verification checks.
type: how-to
audience: Wesley CLI contributors and maintainers
visibility: public
authors: [James Ross, Gemini 3.1 Pro]
created: 2026-12-07T01:48:08-08:00
updated: 2026-12-15T00:55:00-08:00
related: [README.md, AGENTS.md, docs/README.md, CODE_OF_CONDUCT.md]
---

# Contributing to Wesley CLI

This guide describes the standard contribution workflow for `flyingrobots/wesley-cli`, from selecting an issue to verifying a pull request before review. Review [AGENTS.md](AGENTS.md) for git hygiene rules and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for community expectations.

## Contribution workflow

Every change starts from a tracked issue, demonstrates a failing test (`RED`) before implementation (`GREEN`), and passes the full workspace checks before review. Follow these four steps:

1. Check the open frontier with `taskalisk plan --human` or browse open GitHub issues.
2. File new tasks using the templates in `.github/ISSUE_TEMPLATE/` (`issue-dag/2` frontmatter).
3. Open a draft pull request referencing the issue (`Closes flyingrobots/wesley-cli#N` or `Refs flyingrobots/wesley-cli#N`), demonstrate `RED` tests first, then implement until `GREEN`.
4. Run `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` before marking the pull request ready for review.

Changes land through pull requests merged with a merge commit; never amend, rebase, squash, or force-push shared branch history.
