# 如何为一条改写规则新增一条 Lean 定理（ogsql2lean 操作手册）

> 目标读者：**不写 Lean 的 Rust 工程师**。照本文走完约半天到一天；若第一次接触
> Lean 的 tactic 失败信息，留半天调试余量，总计 ≤ 2 天。
> 背景：伞仓 GaussDB_Heptadecagon 仓库的 `docs/lean-sql-equivalence-research.md` §10 thin slice（本仓库内无此文件）；本 crate 是
> metamorphosis 的第三验证引擎（与 QED/VeriEQL 并列）。

## 0. 你在做什么

一条改写规则的安全级别要变成**机器校验的定理**：对任意满足 schema 前提的数据库
实例 `db`，改写前查询 `qo db` 与改写后查询 `qr db` 求值相等：

```lean
theorem r_<rule>_equiv : ∀ (db : Env0), <schema 前提> → qo db = qr db := by
  <tactic 证明>
```

闭环由三层组成，你只需要动第 1、2 层：

| 层 | 位置 | 语言 | 你要做的 |
|---|---|---|---|
| 1. 语义库 sqlsem | `crates/lean/sqlsem/Sqlsem/*.lean` | Lean 4 | （仅当需要新引理时）加一条引理并用 tactic 证明 |
| 2. 发射器 ogsql2lean | `crates/lean/src/` | Rust | 加一个「证明策略」函数，把规则的前后 AST 对译成 IR + 定理 |
| 3. 判定 | sqlsem 项目内 `lake env lean` | Lean | 自动；失败会回传 `Unproven` + 错误摘要 |

**硬纪律**：生成的定理永远不带 `sorry` / `axiom`。证明不出来就返回
`NoProofStrategy`（诚实降级），`lake build` 绿灯永远 = 内核校验过的证明。

## 1. 环境准备（一次性）

```bash
# Lean 工具链（钉版本：sqlsem/lean-toolchain 当前为 leanprover/lean4:v4.37.1）
curl -sSfL https://elan.lean-lang.org/elan-init.sh | sh -s -- -y
export PATH="$HOME/.elan/bin:$PATH"     # 建议写进 shell rc

# 首次构建 sqlsem（自动拉取 Mathlib 并下载预编译 olean 缓存）
cd crates/lean/sqlsem
lake build Sqlsem          # 第一次较慢；Mathlib 缓存来自 lake exe cache get 亦可
```

版本钉死位置（升级需同步改三处）：`sqlsem/lean-toolchain`、
`sqlsem/lakefile.lean` 的 `require mathlib ... @ "v4.37.1"`、以及首次
`lake update` 生成的 `lake-manifest.json`。

## 2. 现有 11 条规则定理（照抄的模板）

按证明深度分三级（引用时不可混为一谈，详见 README 分级表）：

| 规则 | 证明深度 | 语义内容 | sqlsem 引理 | 策略函数 |
|---|---|---|---|---|
| `nvl-to-case` | 实质 | `NVL(a,t)` ≡ `CASE WHEN a IS NULL THEN t ELSE a`（3VL case split） | `eval_nvl_case` | `program.rs::strategy_nvl` |
| `between-to-eq` | 实质 | `col BETWEEN v AND v` ≡ `col = v`（前提：列是 INTEGER） | `between_eq_eval` + `filter_between_eq` | `program.rs::strategy_between` |
| `eliminate-select-star` | 实质 | 全列展开 ≡ 恒等投影（前提：`TableOK`） | `project_cols_id` + `pointwise_cols_id_range` | `program.rs::strategy_star` |
| `or-to-union-all` | 实质 | set 语义下 `WHERE c1 OR c2` ≡ 两分支 UNION（`filter_or_union` + `project_union`） | | `program.rs::strategy_or_union` |
| `in-to-join` | 实质 | IN 半连接 ≡ 投影 INNER JOIN（`join_project_filterin`） | | `program.rs::strategy_in_join` |
| `not-in-to-anti-join` | 实质 | NOT IN ≡ LEFT JOIN+IS NULL，双侧 NOT NULL 前提定理化（`filternotin_leftjoin_isnull`） | | `program.rs::strategy_notin_join` |
| `concat-align` | 展开引理 | `‖`(A-mode) ≡ `concat`(DuckDB)——引理仅展开求值器；DuckDB 行为是 spinduck 实证的 documented axiom | `concatA_concatDd_eval` | `program.rs::strategy_concat` |
| `mod-zero-guard` | 展开引理 | `MOD(n,0)` ≡ `n`——引理仅展开求值器 | `modA_zero_eval` | `program.rs::strategy_mod_zero` |
| `union-to-union-all` | 定义性 rfl | 两侧降译同项（bag 差异在模型外） | — | `program.rs::strategy_union_all` |
| `nvl-to-coalesce` | 定义性 rfl | 2-arg COALESCE 与 NVL 降译同项 | — | `program.rs::strategy_nvl_coalesce` |
| `decode-to-case` | 定义性 rfl | DECODE 与简单 CASE 降译同项（NULL 模式、隐式转换在片段外） | — | `program.rs::strategy_decode` |

已有引理清单（`sqlsem/Sqlsem/Lemmas.lean`）：三值逻辑律 `and3_comm` /
`or3_comm` / `not3_involutive`；投影恒等 `row_map_getD_range` /
`pointwise_cols_id_range` / `project_cols_id` / `project_congr`；
过滤-连接交换 `join_filter_left`；P1 组 `filter_or_union` / `project_union` /
`join_project_filterin` / `filternotin_leftjoin_isnull`；桥接
`filter_congr_eq` / `cell_int_col` / `evalPred_and_congr`。

## 3. 五步新增下一条规则定理（以 `or-to-union-all` 的 set 语义版为例）

### 第 1 步：想清楚定理陈述与前提

先回答两个问题（这一步决定成败，写进 PR 描述）：

1. **命题在 set 语义下是否为真？** bag 语义问题（重复行）不在验证面内。
   `WHERE c1 OR c2` → `UNION ALL` 在 set 语义下是真等式；在 bag 语义下
   `c1 ∧ c2` 的行会出现两次——这正是报告 §2.1 标注的存疑点，不要硬证。
2. **前提是什么？** 例如 `between-to-eq` 需要「BETWEEN 主语列是 INTEGER」
   （`CellInt` 前提，从 schema 抽取）；缺前提的假命题证不出来是**好事**。

### 第 2 步：IR 是否够用？

`crates/lean/src/ir.rs` 目前有：关系层 `Table / Filter / Project /
ProjectStar / Join / Union`；表达式层四则 + `%` + `||` + `NVL` +
CASE-IS-NULL；谓词层比较 + `AND/OR/NOT/IS NULL/BETWEEN`。
若规则输出用到 IR 没有的算子：先在 `sqlsem/Sqlsem/Basic.lean` 定义语义，
再加 Rust 枚举臂与 `emit`——**没有语义就不发射**，宁缺毋滥。

### 第 3 步：写 sqlsem 引理（如果第 2 步加了新算子）

在 `Sqlsem/Lemmas.lean` 加引理。模板（表达式级）：

```lean
theorem eval_my_rule (a b : VExpr) (r : Row) :
    evalVe (VExpr.my_new_op a b) r = evalVe (VExpr.existing_op a b) r := by
  simp only [evalVe]
  cases h : evalVe a r <;> simp [h, isNullOf]   -- case split，3VL 规则的常见收尾
```

模板（关系级，给发射器用的包装）：

```lean
theorem filter_my_rule (e : VExpr) (R : TypedRelation)
    (h : ∀ r ∈ R.rows, <前提>) :
    Filter (Pred.my_new_op e) R = Filter (Pred.existing_op e) R := by
  apply filter_congr_eq
  intro r hr
  exact eval_my_rule e r (h r hr)
```

验证：`cd crates/lean/sqlsem && lake env lean Sqlsem/Lemmas.lean`。
报错读法：`unsolved goals` = tactic 没证完（剩余目标会打印出来）；
`simp made no progress` = simp 闭不上这个形状，改用 `cases`/`rw`。

### 第 4 步：在发射器加「证明策略」

`crates/lean/src/program.rs`，照 `strategy_between` 抄：

1. 用 `decompose()` 取出两侧的 (targets, filter, base) 形状；
2. 结构匹配确认**这对 AST 确实是本规则的产物**（两侧只有规则改的那一处
   不同；不是就 `return None`）；
3. 前提抽取（schema → 定理假设），如 `CellInt`；
4. 产出 `ProofPlan`：`theorem_name`、`premises`（Lean Prop 文本）、
   `tactics`（`intro` + `rw [filter_my_rule …]` 两行）；
5. 在 `emit_program` 的 `match rule` 里挂上你的函数，并把规则 id 加进
   `lib.rs::PROVABLE_RULES`。

发射的是**全量展开的 Lean 文本**（完全限定名、全量实参），不追求漂亮，
只追求 `rw` 能一次性 unify。

### 第 5 步：测试与回归

```bash
cargo test -p metamorphosis-lean                      # 发射形状断言（无需 Lean）
cargo test -p metamorphosis-lean should_prove_all_three_theorems_with_lake -- --nocapture
                                                      # 真实 lake 校验（需工具链）
cargo test -p metamorphosis-lean --test corpus        # 语料发射成功率（判据 b）
```

在 `tests/theorems.rs` 加两个用例：正例（断言含 `theorem r_<rule>_equiv` 且
不含 `sorry`）+ 反例（结构不匹配 → `NoProofStrategy`）。同时把规则对加进
`should_prove_all_three_theorems_with_lake` 的 `cases` 列表。

## 4. 常见失败与排查

| 现象 | 原因 | 处理 |
|---|---|---|
| `lake build Sqlsem` 卡在下载 | Mathlib 首拉 | `lake exe cache get!` 用预编译缓存 |
| `Unproven: unsolved goals` | 策略假设的形状与实际发射不一致 | 看 `Generated/<hash>/Verify.lean` 里的目标文本，回改 `decompose` 匹配 |
| `Unproven: ... CellInt ...` | BETWEEN 主语列不是 INTEGER | 正确拒绝（schema 前提缺失），或 schema 类型没被 `is_int_family` 覆盖 |
| `Unsupported: ...` | 特性在 SPJ 面外 | 正确行为；reason 写明特性名 |
| `lake timed out` | Mathlib 冷构建 | 设 `SQLSEM_LAKE` 指向 lake；首次先手动 `lake build Sqlsem` |

环境变量：`SQLSEM_DIR`（sqlsem 项目路径，默认 crate 相对 `sqlsem/`）、
`SQLSEM_LAKE`（lake 可执行路径，默认 `$PATH` 再退 `~/.elan/bin/lake`）。

## 5. 边界（不要做的事）

- 不要给 bag 语义、ORDER BY/LIMIT、聚合、窗口函数、子查询立定理（§7 硬边界）。
- 不要在 IR 加「语义未定义」的算子图省事（先写 sqlsem 语义，否则不发射）。
- 不要放宽 `strategy_*` 的结构匹配去"凑成功率"——匹配错了 Lean 会拒绝，
  匹配宽了 Lean 会证出**假命题**（发射器 bug = 定理只对错的 IR 成立）。
