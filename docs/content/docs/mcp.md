---
title: MCP server
description: metamorphosis-mcp exposes 6 tools over stdio for AI assistants.
weight: 50
---

`crates/mcp-server` (package `metamorphosis-mcp`, built on `rmcp`) exposes the engine over MCP stdio transport. Two entry points:

```bash
metamorphosis mcp                                        # via the CLI binary
cargo run -p metamorphosis-mcp                           # standalone server
```

## Tools {#tools}

The server registers exactly 6 tools (enforced by a unit test in `crates/mcp-server/src/lib.rs`):

| Tool | Description |
|------|-------------|
| `rewrite_sql` | Rewrite SQL using Safe and Conditional semantic rules; returns rewritten statements with match diagnostics. |
| `suggest_probes` | Generate data-quality probe SQL suggestions using Manual-level rules, with confidence levels and match diagnostics. |
| `list_rules` | List all available rewrite rules with metadata: id, description, category, and safety level. |
| `verify_equivalence` | Verify semantic equivalence of two SQL queries via Z3 SMT — `qed` (default, rich schema constraints) or `verieql` (bounded); schema is required. |
| `extract_schema` | Extract table schema (column names and types) from a directory of DDL SQL files; returns a JSON schema map for `rewrite_sql`/`suggest_probes`. |
| `inline_sql` | Replace parameters/placeholders with literals for executable SQL — named (`#{name}`, procedure vars), positional (`?`), and numbered (`$1`) params. |

## Client config {#client}

```json
{
  "mcpServers": {
    "metamorphosis": {
      "command": "/absolute/path/to/metamorphosis",
      "args": ["mcp"]
    }
  }
}
```

Or point `command` at `cargo run -p metamorphosis-mcp --` during development.
