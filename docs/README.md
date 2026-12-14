---
title: Wesley CLI documentation
subtitle: Spine for living reference pages and architectural decisions
summary: Routes maintainers, emitter authors, and consumers to the living Wesley CLI reference documentation.
type: reference
audience: Wesley CLI maintainers, target emitter authors, and CLI consumers
visibility: public
authors: [James Ross, Gemini 4 Neon]
created: 2026-12-14T09:10:00-08:00
updated: 2026-12-14T10:40:00-08:00
related: [../README.md, topics/feature-matrix/README.md, topics/consumer-migration/README.md]
---

# Wesley CLI documentation

This index routes readers to the living reference documentation for `flyingrobots/wesley-cli`. Each page describes current, verified behavior on `main`; planned work lives in GitHub issues under the Taskalisk roadmap (`flyingrobots/wesley-cli#56`).

## Topics

The topics in Table 1 cover verified capabilities, emitter parity, and contributor contracts across the workspace.

| Topic | Audience | What it covers |
| --- | --- | --- |
| [Feature matrix](topics/feature-matrix/README.md) | Maintainers and target emitter authors | Source-cited capability status across `wesley-cli-canon`, `wesley-cli-lowering`, `wesley-cli-schema`, every `wesley-cli-*` language emitter, Parley-vous integrations, and `corpus/cli-v1` conformance. |
| [Rust consumer migration](topics/consumer-migration/README.md) | Rust CLI consumers and maintainers | Intentional generated-API changes from `3898e32e` to `cli/v1`, SLAPS and Axio migration recipes, and before-and-after differential verification evidence. |

_Table 1. Living documentation topics in `flyingrobots/wesley-cli`._

Use the [root README](../README.md) for quick-start commands and workspace package overview, and consult [RFC 0001 — Wesley CLI Canon](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md) and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md) for the normative specification.
