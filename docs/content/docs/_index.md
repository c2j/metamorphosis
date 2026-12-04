---
title: Docs
description: Build metamorphosis, run rewrite/suggest/verify/inline, and connect the MCP server.
type: docs
icon: fa-solid fa-book
sidebar_root_for: self
sidebar_root_link_self: true
cascade:
  type: docs
  footer_style: slim
---

Metamorphosis is a Cargo workspace. The `metamorphosis` binary comes from `crates/cli`; libraries live in `core`, `rules`, `qed`, `verieql`, and `mcp-server`.

- [Get started](getting-started/)
- [CLI reference](cli-reference/)
- [Built-in rules](rules/)
- [Verification](verification/)
- [MCP server](mcp/)
- [Contributing](contributing/)
{.cards}

> [!NOTE]
> Metamorphosis never parses SQL itself — parsing is delegated to `ogsql-parser`, pulled in as a git dependency pinned at tag `v0.8.31` in the workspace `Cargo.toml`.
