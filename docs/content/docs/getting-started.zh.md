---
title: 快速开始
description: 构建 workspace，运行首次 rewrite、suggest 与 verify。
weight: 10
---

## 前置条件 {#prerequisites}

- Rust 工具链——workspace MSRV 为 `rust-version = "1.75"`（`Cargo.toml`），CI 使用 `stable`。
- 仅此而已：`ogsql-parser` 作为 git 依赖自动拉取（tag `v0.8.31`），`qed`/`verieql` 使用的 Z3 求解器为 vendored 依赖。

## 构建 {#build}

```bash
git clone https://github.com/c2j/metamorphosis.git
cd metamorphosis
cargo build --workspace
```

CLI 二进制为 `metamorphosis`（来自 `crates/cli`）；不安装也可用 `cargo run -p metamorphosis-cli -- ...`。

## 重写 SQL {#rewrite}

```bash
metamorphosis rewrite --file query.sql --schema schema.json
```

Safe 规则自动改写；Conditional 规则在前置条件校验后执行；Manual 规则从不修改 SQL——这类规则请用 `suggest`（见[内置规则](rules/)）。

显式指定规则：

```bash
metamorphosis rewrite --file query.sql --schema schema.json \
  --rules eliminate-select-star,detect-duplicate-eq-keys
```

## 生成探针建议 {#suggest}

```bash
metamorphosis suggest --file query.sql --schema schema.json -o json
```

输出格式：`text`（默认）、`json`、`tsv`、`csv`、`sql-only`。

## 验证等价性 {#verify}

```bash
metamorphosis verify original.sql rewritten.sql --schema schema.json
```

使用内嵌 Z3 SMT 求解器（默认 `qed` 引擎；`--engine verieql` 选择有界验证器——见[验证](verification/)）。

## 内联参数 {#inline}

```bash
metamorphosis inline --file query.sql --param status=active --val 1
```

将 `?`/命名参数替换为字面量，生成可执行 SQL；支持 `--param "d='20260101'::date"` 形式的类型转换，以及通过 `--params-file` 从 JSON 文件加载参数。

## 下一步 {#next}

- [CLI 参考](cli-reference/) — 全部子命令参数。
- [MCP 服务器](mcp/) — 通过 stdio 将引擎暴露给 AI 客户端。
