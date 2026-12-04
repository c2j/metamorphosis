---
title: Metamorphosis
description: SQL semantic rewriting and data-quality probe engine built on the ogsql-parser AST.
---

Metamorphosis consumes the AST produced by [ogsql-parser](https://github.com/c2j/ogsql-parser) — it never parses SQL itself — and applies pluggable rewrite rules to produce rewritten SQL or data-quality probe suggestions. Every output carries a confidence level (High / Medium / Low), and a `SafetyLevel` decides whether a rule auto-executes, runs conditionally, or only emits suggestions.

## Layout

- `crates/core` — engine and abstractions (`RewriteRule` trait, `RewriteEngine`, `RuleRegistry`, `RewriteContext`).
- `crates/rules` — 14 built-in rules.
- `crates/cli` — `metamorphosis` binary with 6 subcommands.
- `crates/qed` — offline equivalence verification via an embedded Z3 SMT solver.
- `crates/verieql` — bounded equivalence verification (OOPSLA 2024 algorithm port, zero metamorphosis deps).
- `crates/mcp-server` — MCP server over stdio with 6 tools.

## Where to go next

- [Documentation]({{< relref "/docs" >}})
- [Get started](docs/getting-started/)
- [CLI reference](docs/cli-reference/)
- [Built-in rules](docs/rules/)
- [Verification](docs/verification/)
- [MCP server](docs/mcp/)
- [Contributing](docs/contributing/)
- [Releases](release/)
