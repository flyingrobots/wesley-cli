# Wesley CLI

> [!IMPORTANT]
> Wesley CLI is a Wesley extension that compiles command-line parsers from Wesley schemas. TypeScript is the only target today; other languages are planned. The work happens in `wesley-cli-lowering`, `wesley-cli-schema` and `wesley-cli-typescript`. The `wesley-cli` crate itself only carries the shared format and profile identifiers.
>
> None of these crates is the Wesley compiler. The compiler, which installs the `wesley` executable, is the [`wesley-bin`](https://github.com/flyingrobots/wesley/tree/main/crates/wesley-bin) crate. Versions of `wesley-cli` up to `0.4.0-alpha.2` on crates.io are old releases of that compiler.

A language-neutral CLI semantic compiler, conformance corpus and native target emitters over [Wesley](https://github.com/flyingrobots/wesley) L1 IR.

Implements [RFC 0001 — Wesley CLI Canon](https://github.com/flyingrobots/wesley/blob/main/docs/rfc/0001-wesley-cli.md) and [ADR 0001](https://github.com/flyingrobots/wesley/blob/main/docs/adr/ADR-0001-adopt-wesley-cli-canon.md).

## Packages

- `wesley-cli`: The `wesley.cli.canon/v1` format and `cli/v1` profile identifiers, and the conformance tests for `corpus/cli-v1/`.
- `wesley-cli-lowering`: Semantic lowering from Wesley L1 IR to validated `wesley.cli.canon/v1` artifacts.
- `wesley-cli-schema`: Shared JSON Schema Draft 2020-12 emitter from `wesley.cli.canon/v1`.
- `wesley-cli-typescript`: Dependency-free ESM TypeScript emitter with optional `--zod` and `--parley-vous` modes, and provenance manifest emission.
- `corpus/cli-v1/`: Language-neutral `cli/v1` conformance vectors.

## License

Apache-2.0 — see [LICENSE](LICENSE) and [NOTICE](NOTICE).
