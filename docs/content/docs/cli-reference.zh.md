---
title: CLI 参考
description: metamorphosis 全部子命令——rewrite、suggest、show-rules、verify、inline、mcp。
weight: 20
---

二进制：`metamorphosis`（基于 clap，`crates/cli`）。权威参数列表请运行 `metamorphosis <子命令> --help`。

## 通用输入选项 {#common}

`rewrite`、`suggest`、`inline` 共用：

| 参数 | 说明 |
|------|------|
| `--file PATH` | SQL 输入文件；缺省时从 stdin 读取。 |
| `--version STR` | 目标 GaussDB 版本字符串，供版本感知规则使用。 |
| `--schema PATH` | Schema JSON 文件（与 `--sql-dir` 互斥）。 |
| `--sql-dir PATH` | 扫描目录中的 DDL 构建 schema map（与 `--schema` 互斥）。 |
| `--rules LIST` | 逗号分隔的规则 ID 列表。 |
| `--procedure PATH` | 存储过程源码上下文。 |
| `--from-procedure` | 将输入视为过程体。 |
| `--input-format FORMAT` | `sql`（默认）或 `csv`。 |
| `--mybatis` | 输出 MyBatis 风格结果（如支持）。 |

## rewrite {#rewrite}

使用 Safe 规则（以及通过前置条件校验后的 Conditional 规则）重写 SQL。Manual 规则从不修改 SQL。

```bash
metamorphosis rewrite --file query.sql --schema schema.json [--rules a,b] [--version 5.0]
```

## suggest {#suggest}

使用 Manual 规则生成数据质量探针建议——绝不改写 SQL。

```bash
metamorphosis suggest --file query.sql --schema schema.json -o json
```

`-o/--output`：`text`（默认）、`json`、`tsv`、`csv`、`sql-only`。

## show-rules {#show-rules}

列出全部内置规则及其元数据（id、描述、类别、安全级别、版本范围），见[内置规则](rules/)。

```bash
metamorphosis show-rules
```

## verify {#verify}

证明两个 SQL 查询的语义等价性。

```bash
metamorphosis verify <original.sql> <rewritten.sql> \
  [--schema schema.json | --sql-dir dir] \
  [--engine qed|verieql] [--bound N] [-o text|json|...]
```

- `--engine` 默认为 `qed`（内嵌 Z3）；`verieql` 选择有界验证器。
- `--bound` 设置验证边界（默认 `2`）。
- `-o/--output` 默认为 `text`。
- `--fail-on-inconclusive` 在 `Unknown`/`Timeout` 结果时以状态码 `2` 退出（默认关闭）。

退出码：`0` = `Equivalent`（或未加该 flag 时的不确定结果），`1` = 证明 `NotEquivalent`/用法错误，`2` = 开启 `--fail-on-inconclusive` 时的不确定结果。`qed` 编码的建模边界详见[验证](verification/)。

## inline {#inline}

将参数/占位符替换为字面量，生成可执行 SQL。

```bash
metamorphosis inline --file query.sql \
  --param status=active --param "d='20260101'::date" \
  --param-string code=1 --val 42 --params-file params.json \
  -o sql-only
```

- `--param NAME=VALUE`（可重复）：命名参数，自动推断类型（integer / float / boolean / NULL / 引号字符串 / 前导零编码）；支持 `'20260101'::date` 形式的类型转换——包含引号或 `::` 的值需用双引号包裹以免被 shell 截断。
- `--param-string NAME=VALUE`（可重复）：强制按 String 类型处理，跳过推断。
- `--val VALUE`（可重复）：按顺序提供的位置参数，推断规则相同。
- `--params-file PATH`：从 JSON 文件加载参数。
- `-o/--output`：与 `suggest` 相同的 `OutputFormat` 集合（默认 `sql-only`）。

## mcp {#mcp}

通过 stdio 启动 MCP 服务器，供 AI 助手集成，详见 [MCP 服务器](mcp/)。

```bash
metamorphosis mcp
```
