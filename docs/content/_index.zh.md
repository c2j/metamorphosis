---
title: Metamorphosis
description: 基于 ogsql-parser AST 的 SQL 语义重写与数据质量探针引擎。
---

Metamorphosis 只消费 [ogsql-parser](https://github.com/c2j/ogsql-parser) 输出的 AST，从不直接解析 SQL；通过可插拔规则对 AST 进行改写或诊断，输出重写后的 SQL 或数据质量探针建议。所有输出都带置信度（High / Medium / Low），并由 `SafetyLevel` 决定规则是自动执行、条件执行还是仅生成建议。

## 仓库结构

- `crates/core` — 引擎与抽象层（`RewriteRule` trait、`RewriteEngine`、`RuleRegistry`、`RewriteContext`）。
- `crates/rules` — 14 个内置规则。
- `crates/cli` — `metamorphosis` 二进制，6 个子命令。
- `crates/qed` — 基于内嵌 Z3 SMT 求解器的离线等价性验证。
- `crates/verieql` — 有界等价性验证（OOPSLA 2024 算法移植，零 metamorphosis 依赖）。
- `crates/mcp-server` — 基于 stdio 的 MCP 服务器，6 个工具。

## 从这里开始

- [文档]({{< relref "/docs" >}})
- [快速开始](docs/getting-started/)
- [CLI 参考](docs/cli-reference/)
- [内置规则](docs/rules/)
- [验证](docs/verification/)
- [MCP 服务器](docs/mcp/)
- [贡献指南](docs/contributing/)
- [版本说明](release/)
