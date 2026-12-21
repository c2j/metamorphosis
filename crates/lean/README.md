# metamorphosis-lean — ogsql2lean（第三验证引擎，Lean 4 内核校验）

把 metamorphosis 改写规则的前后 AST 对译成 **Lean 4 等价定理**，用 `lake env lean`
做内核校验。与 QED（Z3）/ VeriEQL 并列的第三验证引擎，**零 Z3 依赖**——纯字符串
发射 + 内核校验过的证明（无 `sorry` / `axiom`）。

依据：伞仓 GaussDB_Heptadecagon 仓库的 `docs/lean-sql-equivalence-research.md` §6（架构）/ §10（thin slice 计划）——该文件在本仓库（metamorphosis）内不存在。

## 第三方复现

一键复现脚本 + 环境清单 + 完整验证说明：

- **一键复现**：`bash crates/lean/scripts/repro.sh`（加 `--skip-bench` 跳过三引擎基准，只验 Lean）
- **环境清单**：`bash crates/lean/scripts/collect-versions.sh`（写入 ENV-INFO.md）
- **复现指南**：[docs/REPRODUCE.md](docs/REPRODUCE.md) — 前置条件、三条验证路径、预期输出、已知边界
- **案例矩阵**：[docs/case-matrix.md](docs/case-matrix.md) — 123 条案例（Proven 47 / Refused 61 / Corpus 15），由测试自动生成
- **三引擎对比**：[docs/engine-comparison.md](docs/engine-comparison.md) — QED / VeriEQL / Lean 性能基准与分歧分析
- **新增规则**：[docs/add-rule-theorem.md](docs/add-rule-theorem.md) — 非 Lean 工程师操作手册

## 组成

```
crates/lean/
├── src/                    # Rust 发射器 ogsql2lean
│   ├── ir.rs               #   目标 IR（镜像 sqlsem 模型）+ Lean 文本发射
│   ├── schema.rs           #   有序 schema（保留 CREATE TABLE 列序）
│   ├── lower.rs            #   Statement::Select → IR（SPJ 子集，面外精确拒绝）
│   ├── program.rs          #   Env 结构 + qo/qr 定义 + 定理 + 每规则证明策略
│   ├── runner.rs           #   lake build / lake env lean 调用与判定
│   └── error.rs
├── sqlsem/                 # Lean 4 语义库（独立 lake 项目，钉 Mathlib）
│   ├── Sqlsem/Basic.lean   #   TypedRelation / Option 列 / 3VL / SPJ 算子 / 表达式语义
│   └── Sqlsem/Lemmas.lean  #   3VL 律、投影恒等、between≡eq、NVL≡CASE、filter-join 交换
├── docs/add-rule-theorem.md  # 新增规则定理的操作手册（非 Lean 工程师可照做）
└── tests/                  #   123 案例矩阵（逐案例期望断言+内核校验）+ 定理发射断言 + 语料发射成功率 + 三引擎基准
```

## 用法

```bash
# 三引擎之一（与前两个引擎同样的两个 SQL 文件 + schema）
metamorphosis verify orig.sql rew.sql --engine lean --rule between-to-eq --sql-dir schema/
# --schema 亦接受 schema JSON（与 QED/VeriEQL 同格式）或 DDL 文本（自动识别）
# 结果：✓ Equivalent（内核校验；端到端秒级/条，实算值随环境浮动，
#      见 docs/engine-comparison.md §4.2——主开销是 lake env lean 进程启动，
#      非内核校验本身——内核校验 <100ms）
#      ? Unproven（定理被内核拒绝：语义缺口或前提缺失）
#      × Unsupported（SPJ 面外）/ × NoProofStrategy（该规则暂无证明策略）
```

## 可证规则与证明深度（诚实分级）

11 条可证规则（`--rule` 取值）按**证明深度**分三级——内核全部通过（47/47 正案例），
但定理的语义内容不同，引用时不可混为一谈：

| 规则 | 证明性质 | 定理内容 |
|---|---|---|
| `between-to-eq` | 实质语义定理 | 退化 BETWEEN ≡ 等值（3VL 情形分裂，`between_eq_eval`） |
| `nvl-to-case` | 实质语义定理 | NVL(a,t) ≡ CASE WHEN a IS NULL THEN t ELSE a（3VL，`eval_nvl_case`） |
| `eliminate-select-star` | 实质语义定理 | 全列投影 ≡ 恒等投影（逐行点wise，`project_cols_id`） |
| `or-to-union-all` | 实质语义定理 | set 语义下 OR 过滤 ≡ 两分支并（`filter_or_union` + `project_union`） |
| `in-to-join` | 实质语义定理 | IN 半连接 ≡ 投影 INNER JOIN（`join_project_filterin`） |
| `not-in-to-anti-join` | 实质语义定理 | NOT IN ≡ LEFT JOIN+IS NULL，**双侧 NOT NULL 前提定理化**（`filternotin_leftjoin_isnull`） |
| `concat-align` | 定义展开引理 | `‖`(A-mode) ≡ `concat`(DuckDB)，引理仅展开表达式求值器（`concatA_concatDd_eval`；DuckDB 行为本身是 spinduck 实证的 documented axiom） |
| `mod-zero-guard` | 定义展开引理 | MOD(n,0) ≡ n，引理仅展开求值器（`modA_zero_eval`） |
| `union-to-union-all` | 定义性 rfl | 两侧降译为同一 `Union` IR 项，证明为 `rfl`——等价性由降译规则编码，对「openGauss 语义是否等价」证明力为零（bag 差异在模型外） |
| `nvl-to-coalesce` | 定义性 rfl | 2-arg COALESCE 与 NVL 降译同项，`rfl` |
| `decode-to-case` | 定义性 rfl | DECODE 与简单 CASE 降译同项，`rfl`（NULL=NULL 匹配、隐式转换恰在模型片段外） |

三条 rfl 规则与两条展开引理在模型片段内无法做成实质定理：DECODE/CASE 与
UNION/UNION ALL 真正 diverge 的特征（NULL 模式匹配、隐式类型转换、bag 多重性）
都恰好在本薄片之外——如实标注，不虚报。逐案例实际判定见
[docs/case-matrix.md](docs/case-matrix.md)（由测试生成，头部计数为内核实际结果）。

## 语义模型（sqlsem，set 语义薄片）

- 关系 = 列数标签 + `Finset Row`（集合语义，bag 多重性明确在面外）；
- 单元格 = `Option Dom`（NULL = `none`），谓词求值 = `Option Bool` 三值逻辑，
  `Filter` 只保留 `some true`；
- 关系算子：`Filter / Project / ProjectStar / Join / LeftJoin / Union /
  FilterIn / FilterNotIn`；谓词：比较、`AND/OR/NOT`、`IS NULL`、`BETWEEN`；
  表达式白名单：四则、`%`（及 A-mode `MOD(n,0)` 形 `modA`）、`||`（标准
  NULL 传播形与 A-mode `concatA`）、DuckDB `concat`（`concatDd`）、`NVL`、
  `CASE WHEN e IS NULL …`（`caseWhen`）、等值 CASE 链 `caseEq`（DECODE 与
  简单 `CASE s WHEN …` 均降译到此，NULL 模式拒绝）；前提以显式定理假设存在
  （`TableOK`、`CellInt`、双侧 NOT NULL）——这是 Lean 轴相对 SMT 的核心
  卖点（前提可读可审）。

形状参照 SeQLean（arXiv 2611.33181），代码自写（LeanDatabase 无 License，
只作参考不 vendor）。

## 工具链（钉版本）

- Lean `v4.37.1`（`sqlsem/lean-toolchain`）
- Mathlib `v4.37.1`（`sqlsem/lakefile.lean`），首次构建走 `lake exe cache get`
  预编译缓存
- `lake` 不在 PATH 时：装 elan 或设 `SQLSEM_LAKE`；sqlsem 路径可用 `SQLSEM_DIR`
  覆盖（默认 crate 相对 `sqlsem/`）。

## 判据契约（诚实性）

| 结果 | 含义 | 退出码 |
|---|---|---|
| `Equivalent` | 内核接受了证明 | 0 |
| `Unproven` | 定理被拒绝（不可证 / 前提缺失） | 1 |
| `Unsupported` | 语句在 SPJ 面外（拒绝并给理由） | 2 |
| `NoProofStrategy` | 降译成功但该规则无 tactic 模板 | 2 |
| `ToolchainError` | lake 缺失 / 构建失败 | 1 |

`sorry` 警告按失败处理；发射器永远不会为"看起来该成立"的命题放宽结构匹配。
