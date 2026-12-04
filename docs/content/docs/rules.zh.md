---
title: 内置规则
description: metamorphosis-rules::builtin_rules 注册的 14 个规则及其类别与安全级别。
weight: 30
---

`crates/rules/src/lib.rs::builtin_rules()` 注册 14 个规则。运行时元数据与 `metamorphosis show-rules` 输出一致。

安全级别（`crates/core` 中的 `SafetyLevel`）：

- **Safe** — 语义等价，引擎自动执行。
- **Conditional** — 仅当前置条件满足时语义等价，引擎先校验前置条件。
- **Manual** — 非改写规则，只生成建议/探针，绝不修改 SQL。

## 改写规则 {#rewrite-rules}

| 规则 ID | 类别 | 安全级别 | 作用 |
|---------|------|----------|------|
| `eliminate-select-star` | Semantic | Safe | 用 schema 元数据把 `SELECT *` 替换为显式列名。 |
| `between-to-eq` | Semantic | Safe | 当上下界相等时把 `col BETWEEN v AND v` 改写为 `col = v`。 |
| `nvl-to-case` | Semantic | Safe | 把 `NVL(a, b)` 改写为 `CASE WHEN a IS NULL THEN b ELSE a END`。 |
| `union-to-union-all` | Performance | Safe | 对无去重需求的集合运算把 `UNION` 转为 `UNION ALL`。 |
| `delete-to-truncate` | Performance | Conditional | 把全表 `DELETE`（无 WHERE）转为 `TRUNCATE`。 |
| `or-to-union-all` | Performance | Conditional | 把顶层 `WHERE ... OR ...` 拆分为多个 `UNION ALL` 查询。 |
| `subquery-to-join` | Performance | Conditional | 把 `WHERE` 子查询（`EXISTS`、`IN`、`NOT EXISTS`、`NOT IN`）转为 JOIN；对标量子查询给出改写建议。 |

## 探针/建议规则 {#probe-rules}

| 规则 ID | 类别 | 安全级别 | 作用 |
|---------|------|----------|------|
| `detect-duplicate-eq-keys` | DataQuality | Manual | 从等值条件检测候选键，生成唯一性探针。 |
| `extract-candidate-values` | DataQuality | Manual | 生成探针 SQL，展示参数化 `WHERE` 等值列的现有取值。 |
| `probe-param-range` | DataQuality | Manual | 为参数化等值列生成 `MIN`/`MAX`/`COUNT(DISTINCT)` 探针 SQL。 |
| `probe-null-ratio` | DataQuality | Manual | 生成探针 SQL，度量 `WHERE`/`JOIN` 条件列的 NULL 比例。 |
| `probe-data-skew` | DataQuality | Manual | 生成探针 SQL，展示 `GROUP BY` 列的取值分布。 |
| `probe-join-integrity` | DataQuality | Manual | 生成探针 SQL，检查 JOIN 查询的参照完整性。 |
| `reject-no-where-dml` | Safety | Manual | 对缺少 `WHERE` 的 `UPDATE`/`DELETE` 给出告警。 |

## 选择规则 {#selecting}

```bash
metamorphosis rewrite --file q.sql --schema s.json \
  --rules eliminate-select-star,subquery-to-join
```

`rewrite` 应用 Safe + Conditional 规则；`suggest` 应用 Manual 规则。规则 ID 即上表中的 kebab-case 字符串（`metamorphosis show-rules` 亦可查看）。

每条改写输出都带置信度（High / Medium / Low），规则还可声明与目标 `GaussVersion` 绑定的 `version_range`——用 `--version` 参数加以约束。
