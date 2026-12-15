---
title: CLI reference
description: All metamorphosis subcommands — rewrite, suggest, show-rules, verify, inline, mcp.
weight: 20
---

Binary: `metamorphosis` (clap-based, `crates/cli`). Run `metamorphosis <subcommand> --help` for the authoritative flag list.

## Common input options {#common}

Shared by `rewrite`, `suggest`, and `inline`:

| Flag | Description |
|------|-------------|
| `--file PATH` | SQL input file. When omitted, SQL is read from stdin. |
| `--version STR` | Target GaussDB version string for version-aware rules. |
| `--schema PATH` | Schema JSON file (mutually exclusive with `--sql-dir`). |
| `--sql-dir PATH` | Build the schema map by scanning a directory of DDL (mutually exclusive with `--schema`). |
| `--rules LIST` | Comma-separated rule IDs to enable. |
| `--procedure PATH` | Stored-procedure source file context. |
| `--from-procedure` | Treat input as procedure body. |
| `--input-format FORMAT` | `sql` (default) or `csv`. |
| `--mybatis` | Emit MyBatis-flavored output where supported. |

## rewrite {#rewrite}

Rewrites SQL using Safe rules (and Conditional rules after precondition checks). Manual rules never modify SQL.

```bash
metamorphosis rewrite --file query.sql --schema schema.json [--rules a,b] [--version 5.0]
```

## suggest {#suggest}

Generates data-quality probe suggestions using Manual rules — never rewrites.

```bash
metamorphosis suggest --file query.sql --schema schema.json -o json
```

`-o/--output`: `text` (default), `json`, `tsv`, `csv`, `sql-only`.

## show-rules {#show-rules}

Lists all built-in rules with metadata (id, description, category, safety level, version range). See [Built-in rules](rules/).

```bash
metamorphosis show-rules
```

## verify {#verify}

Proves semantic equivalence of two SQL queries.

```bash
metamorphosis verify <original.sql> <rewritten.sql> \
  [--schema schema.json | --sql-dir dir] \
  [--engine qed|verieql] [--bound N] [-o text|json|...]
```

- `--engine` defaults to `qed` (embedded Z3); `verieql` selects the bounded verifier.
- `--bound` sets the verification bound (default `2`).
- `-o/--output` defaults to `text`.
- `--fail-on-inconclusive` exits with status `2` on `Unknown`/`Timeout` results (off by default).

Exit codes: `0` = `Equivalent` (or inconclusive without the flag), `1` = proven `NotEquivalent`/usage error, `2` = inconclusive with `--fail-on-inconclusive`. See [Verification](verification/) for the modeling boundaries of the `qed` encoding.

## inline {#inline}

Substitutes parameters/placeholders with literal values to produce executable SQL.

```bash
metamorphosis inline --file query.sql \
  --param status=active --param "d='20260101'::date" \
  --param-string code=1 --val 42 --params-file params.json \
  -o sql-only
```

- `--param NAME=VALUE` (repeatable): named parameter, type inferred (integer / float / boolean / NULL / quoted string / leading-zero code); typed casts like `'20260101'::date` supported — wrap values containing quotes or `::` in double quotes for the shell.
- `--param-string NAME=VALUE` (repeatable): forces String type, bypassing inference.
- `--val VALUE` (repeatable): positional parameter in order, same inference rules.
- `--params-file PATH`: load parameters from JSON.
- `-o/--output`: same `OutputFormat` set as `suggest` (default `sql-only`).

## mcp {#mcp}

Starts the MCP server over stdio for AI-assistant integration. See [MCP server](mcp/).

```bash
metamorphosis mcp
```
