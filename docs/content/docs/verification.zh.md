---
title: 验证
description: 使用 qed（Z3 SMT）与 verieql（有界）引擎证明 SQL 重写的语义等价性。
weight: 40
---

`metamorphosis verify` 检查重写后的查询与原查询返回相同结果。通过 `--engine` 选择两种引擎：

| 引擎 | Crate | 方式 |
|------|-------|------|
| `qed`（默认） | `crates/qed` | 将 SQL 查询翻译为 SMT 公式，用内嵌 Z3 求解器证明等价性。离线运行，无需数据库。 |
| `verieql` | `crates/verieql` | 移植自 OOPSLA 2024 论文的有界等价性验证算法；不依赖 metamorphosis 其他 crate。 |

## 用法 {#usage}

```bash
metamorphosis verify original.sql rewritten.sql \
  --schema schema.json \
  --engine qed \
  --bound 2 \
  -o text
```

- 位置参数：`original` 与 `rewritten` SQL 文件。
- `--schema PATH` / `--sql-dir PATH`：schema 来源（互斥）。
- `--bound N`：验证边界，默认 `2`。
- `-o/--output`：`text`（默认）或 `json`。

## 置信度模型 {#confidence}

验证与规则级的 `SafetyLevel`/置信度模型互补：Safe 规则自动执行，Conditional 规则在前置条件校验后执行，Manual 规则只产出探针。`verify` 能对具体的一次重写给出证明（或反例），让你在生产使用前确认语义未变。

## Workspace 说明 {#workspace}

`crates/qed` 与 `crates/verieql` 均以 `vendored` feature 依赖 `z3`，求解器随构建编译——无需系统安装 Z3。`cargo build --workspace` 即可覆盖两者。
