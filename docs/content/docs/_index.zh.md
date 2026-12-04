---
title: 文档
description: 构建 metamorphosis，运行 rewrite/suggest/verify/inline，并接入 MCP 服务器。
type: docs
icon: fa-solid fa-book
sidebar_root_for: self
sidebar_root_link_self: true
cascade:
  type: docs
  footer_style: slim
---

Metamorphosis 是一个 Cargo workspace。`metamorphosis` 二进制来自 `crates/cli`；库代码位于 `core`、`rules`、`qed`、`verieql`、`mcp-server`。

- [快速开始](getting-started/)
- [CLI 参考](cli-reference/)
- [内置规则](rules/)
- [验证](verification/)
- [MCP 服务器](mcp/)
- [贡献指南](contributing/)
{.cards}

> [!NOTE]
> Metamorphosis 自身不解析 SQL——解析由 `ogsql-parser` 完成，通过 workspace `Cargo.toml` 中固定在 tag `v0.8.31` 的 git 依赖引入。
