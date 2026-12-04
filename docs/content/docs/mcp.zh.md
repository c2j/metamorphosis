---
title: MCP 服务器
description: metamorphosis-mcp 通过 stdio 暴露 6 个工具，供 AI 助手调用。
weight: 50
---

`crates/mcp-server`（包名 `metamorphosis-mcp`，基于 `rmcp`）通过 MCP stdio 传输暴露引擎能力。两种启动方式：

```bash
metamorphosis mcp                                        # 通过 CLI 二进制
cargo run -p metamorphosis-mcp                           # 独立服务器
```

## 工具 {#tools}

服务器恰好注册 6 个工具（由 `crates/mcp-server/src/lib.rs` 中的单元测试强制保证）：

| 工具 | 说明 |
|------|------|
| `rewrite_sql` | 使用 Safe 与 Conditional 语义规则重写 SQL，返回改写语句与匹配诊断。 |
| `suggest_probes` | 使用 Manual 级规则生成数据质量探针 SQL 建议，含置信度与匹配诊断。 |
| `list_rules` | 列出全部可用重写规则及元数据：id、描述、类别与安全级别。 |
| `verify_equivalence` | 通过 Z3 SMT 验证两个 SQL 查询的语义等价性——`qed`（默认，丰富 schema 约束）或 `verieql`（有界验证）；需要 schema。 |
| `extract_schema` | 从 DDL SQL 文件目录提取表结构（列名与类型），返回供 `rewrite_sql`/`suggest_probes` 使用的 JSON schema map。 |
| `inline_sql` | 将参数/占位符替换为字面量以生成可直接执行的 SQL——支持命名参数（`#{name}`、存储过程变量）、位置参数（`?`）与编号参数（`$1`）。 |

## 客户端配置 {#client}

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

开发时也可将 `command` 指向 `cargo run -p metamorphosis-mcp --`。
