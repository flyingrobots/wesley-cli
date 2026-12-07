# Changelog

All notable changes to `wesley-cli` are documented in this file.

## Unreleased

- Publish language-neutral `cli/v1` conformance corpus under `corpus/cli-v1/` with Rust validation tests (`flyingrobots/wesley-cli#2`, `Refs flyingrobots/wesley#1062`).
- Added `wesley-cli-schema` crate implementing shared JSON Schema Draft 2020-12 emission for `wesley.cli.canon/v1` contracts (RFC 0001 §6.1, `flyingrobots/wesley-cli#3`).
- Added `wesley-cli-lowering` crate to lower Wesley L1 IR into validated `wesley.cli.canon/v1` artifacts under `cli/v1` (RFC 0001 §2.2, §3).
- Initialized `flyingrobots/wesley-cli` repository scaffold and Taskalisk issue templates.
