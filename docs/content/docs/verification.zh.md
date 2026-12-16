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
- `--bound N`：验证边界，默认 `2`（VeriEQL 引擎）。
- `-o/--output`：`text`（默认）或 `json`。
- `--fail-on-inconclusive`：结果不确定（`Unknown`/`Timeout`）时以状态码 `2` 退出。默认关闭。

## 退出码 {#exit-codes}

| 码 | 含义 |
|----|------|
| `0` | 证明 `Equivalent`——或未开启 `--fail-on-inconclusive` 时的 `Unknown`/`Timeout`（默认情况下不确定结果不导致命令失败）。 |
| `1` | 证明 `NotEquivalent`（存在真实反例），或验证前发生用法/IO 错误。 |
| `2` | 开启 `--fail-on-inconclusive` 时的不确定结果（`Unknown`/`Timeout`）。 |

## 建模边界 {#modeling-boundaries}

`qed` 引擎内嵌的 Z3 编码是语法层编码，不是完整的 SQL 语义模型。`verieql` 引擎使用不同的有界算法，适用范围由 `--bound` 决定。以下边界适用于 `qed` 引擎：

- **字面量**：`String`/`Float` 字面量按精确值 intern（十六进制编码的符号名，无哈希），并在单次验证运行内对两个被比较查询中的所有不同字面量断言两两不等。该不等性按类型、按运行隔离：不关联 `'1'`（字符串）与 `1.0`（浮点），也不跨越不同的 `verify` 调用。
- **函数与未知运算符**：`UPPER(x)`、`LOWER(x)`、`LIKE` 等编码为按结构化 payload 键控的无解释常量。相同调用共享同一符号，不同调用得到不同符号——但**不建模函数语义**。依赖函数行为的等价性（如 `UPPER(x) = UPPER(y)` 与 `x = y`）可能返回 `Unknown`/`NotEquivalent`，需人工复核。
- **NULL / 三值逻辑**：QED 编码将 `NULL` 建模为单一常量，**不能**忠实编码 SQL 三值逻辑（`NULL` 比较、可空列上的 `NOT IN` 等）。涉及可空列的结果仅供参考——应对照真实数据或人工复核。

涉及上述任一情形的重写，其 `Equivalent` 结论应额外谨慎；CI 门禁建议配合 `--fail-on-inconclusive` 并人工复核。

## 置信度模型 {#confidence}

验证与规则级的 `SafetyLevel`/置信度模型互补：Safe 规则自动执行，Conditional 规则在前置条件校验后执行，Manual 规则只产出探针。`verify` 能对具体的一次重写给出证明（或反例），让你在生产使用前确认语义未变。

## Workspace 说明 {#workspace}

`crates/qed` 与 `crates/verieql` 均以 `vendored` feature 依赖 `z3`，求解器随构建编译——无需系统安装 Z3。`cargo build --workspace` 即可覆盖两者。
