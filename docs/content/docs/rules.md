---
title: Built-in rules
description: The 14 rules registered by metamorphosis-rules::builtin_rules, with category and safety level.
weight: 30
---

`crates/rules/src/lib.rs::builtin_rules()` registers 14 rules. `metamorphosis show-rules` prints the same metadata at runtime.

Safety levels (`SafetyLevel` in `crates/core`):

- **Safe** — semantically equivalent; the engine auto-executes.
- **Conditional** — equivalent only when preconditions hold; the engine verifies them first.
- **Manual** — not a rewrite; generates suggestions/probes only, never modifies SQL.

## Rewrite rules {#rewrite-rules}

| Rule ID | Category | Safety | What it does |
|---------|----------|--------|--------------|
| `eliminate-select-star` | Semantic | Safe | Replaces `SELECT *` with explicit column names from schema metadata. |
| `between-to-eq` | Semantic | Safe | Rewrites `col BETWEEN v AND v` to `col = v` when bounds are equal. |
| `nvl-to-case` | Semantic | Safe | Rewrites `NVL(a, b)` to `CASE WHEN a IS NULL THEN b ELSE a END`. |
| `union-to-union-all` | Performance | Safe | Converts `UNION` to `UNION ALL` for dedup-free set operations. |
| `delete-to-truncate` | Performance | Conditional | Converts full-table `DELETE` (no WHERE) to `TRUNCATE`. |
| `or-to-union-all` | Performance | Conditional | Splits top-level `WHERE ... OR ...` into multiple `UNION ALL` queries. |
| `subquery-to-join` | Performance | Conditional | Converts `WHERE` subqueries (`EXISTS`, `IN`, `NOT EXISTS`, `NOT IN`) to JOINs; suggests scalar-subquery rewrites. |

## Probe / suggestion rules {#probe-rules}

| Rule ID | Category | Safety | What it does |
|---------|----------|--------|--------------|
| `detect-duplicate-eq-keys` | DataQuality | Manual | Detects candidate keys from equality conditions; generates a uniqueness probe. |
| `extract-candidate-values` | DataQuality | Manual | Generates probe SQL showing existing values of parameterized `WHERE` equality columns. |
| `probe-param-range` | DataQuality | Manual | Probe SQL for `MIN`/`MAX`/`COUNT(DISTINCT)` of parameterized equality columns. |
| `probe-null-ratio` | DataQuality | Manual | Probe SQL measuring the NULL ratio of `WHERE`/`JOIN` condition columns. |
| `probe-data-skew` | DataQuality | Manual | Probe SQL showing value distribution for `GROUP BY` columns. |
| `probe-join-integrity` | DataQuality | Manual | Probe SQL checking referential integrity for JOIN queries. |
| `reject-no-where-dml` | Safety | Manual | Warns on `UPDATE`/`DELETE` without a `WHERE` clause. |

## Selecting rules {#selecting}

```bash
metamorphosis rewrite --file q.sql --schema s.json \
  --rules eliminate-select-star,subquery-to-join
```

`rewrite` applies Safe + Conditional rules; `suggest` applies Manual rules. Rule IDs are the kebab-case strings above (also shown by `metamorphosis show-rules`).

Every rewrite output carries a confidence (High / Medium / Low) and rules may declare a `version_range` tied to the target `GaussVersion` — pass `--version` to constrain them.
