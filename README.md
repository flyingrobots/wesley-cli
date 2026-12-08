# Wesley CLI

> [!IMPORTANT]
> The `wesley-cli` crate is this project: a Wesley extension that compiles CLI parsers for several languages. It is not the Wesley compiler. The compiler, which installs the `wesley` executable, is the [`wesley-bin`](https://github.com/flyingrobots/wesley/tree/main/crates/wesley-bin) crate. Versions of `wesley-cli` up to `0.4.0-alpha.2` on crates.io are old releases of that compiler.

Language-neutral CLI semantic compiler, conformance corpus, and native target emitters over [Wesley](https://github.com/flyingrobots/wesley) L1 IR.

Implements [RFC 0001 — Wesley CLI Canon](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md) and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md).

## Packages

- `wesley-cli`: Semantic lowering (`L1 IR -> wesley.cli.canon/v1`), CLI driver, and provenance manifest emission.
- `wesley-cli-schema`: Shared JSON Schema Draft 2020-12 emitter from `wesley.cli.canon/v1`.
- `wesley-cli-typescript`: Dependency-free ESM TypeScript emitter with optional `--zod` and `--parley-vous` modes.
- `corpus/cli-v1/`: Language-neutral `cli/v1` conformance vectors.

## License

Apache-2.0 — see [LICENSE](LICENSE) and [NOTICE](NOTICE).
