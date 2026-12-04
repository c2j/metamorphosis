---
title: Get started
description: Build the workspace and run your first rewrite, suggestion, and verification.
weight: 10
---

## Prerequisites {#prerequisites}

- Rust toolchain — workspace MSRV is `rust-version = "1.75"` (`Cargo.toml`). CI uses `stable`.
- That's it: `ogsql-parser` is fetched automatically as a git dependency (tag `v0.8.31`), and the Z3 solver used by `qed`/`verieql` is vendored.

## Build {#build}

```bash
git clone https://github.com/c2j/metamorphosis.git
cd metamorphosis
cargo build --workspace
```

The CLI binary is `metamorphosis` (from `crates/cli`); `cargo run -p metamorphosis-cli -- ...` works without installing.

## Rewrite SQL {#rewrite}

```bash
metamorphosis rewrite --file query.sql --schema schema.json
```

Safe rules rewrite automatically; Conditional rules run after precondition checks; Manual rules never modify SQL — use `suggest` for those (see [Built-in rules](rules/)).

Filter rules explicitly:

```bash
metamorphosis rewrite --file query.sql --schema schema.json \
  --rules eliminate-select-star,detect-duplicate-eq-keys
```

## Generate probes {#suggest}

```bash
metamorphosis suggest --file query.sql --schema schema.json -o json
```

Output formats: `text` (default), `json`, `tsv`, `csv`, `sql-only`.

## Verify equivalence {#verify}

```bash
metamorphosis verify original.sql rewritten.sql --schema schema.json
```

Uses the embedded Z3 SMT solver (`qed` engine by default; `--engine verieql` selects the bounded verifier — see [Verification](verification/)).

## Inline parameters {#inline}

```bash
metamorphosis inline --file query.sql --param status=active --val 1
```

Replaces `?`/named parameters with literals to produce executable SQL; supports typed casts like `--param "d='20260101'::date"` and JSON parameter files via `--params-file`.

## Next steps {#next}

- [CLI reference](cli-reference/) — every subcommand flag.
- [MCP server](mcp/) — expose the engine to AI clients over stdio.
