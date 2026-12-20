# metamorphosis-lean — ogsql2lean（第三验证引擎，Lean 4 内核校验）

把 metamorphosis 改写规则的前后 AST 对译成 **Lean 4 等价定理**，用 `lake env lean`
做内核校验。与 QED（Z3）/ VeriEQL 并列的第三验证引擎，**零 Z3 依赖**——纯字符串
发射 + 内核校验过的证明（无 `sorry` / `axiom`）。

依据：伞仓 `docs/lean-sql-equivalence-research.md` §6（架构）/ §10（thin slice 计划）。

## 第三方复现

一键复现脚本 + 环境清单 + 完整验证说明：

- **一键复现**：`bash crates/lean/scripts/repro.sh`（加 `--skip-bench` 跳过三引擎基准，只验 Lean）
- **环境清单**：`bash crates/lean/scripts/collect-versions.sh`（写入 ENV-INFO.md）
- **复现指南**：[docs/REPRODUCE.md](docs/REPRODUCE.md) — 前置条件、三条验证路径、预期输出、已知边界
- **案例矩阵**：[docs/case-matrix.md](docs/case-matrix.md) — 115 条案例（Proven 47 / Refused 53 / Corpus 15），由测试自动生成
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
├── docs/add-rule-theorem.md  # 新增第四条规则定理的操作手册（非 Lean 工程师可照做）
└── tests/                  #   三定理发射断言 + lake 全链路 + 语料发射成功率
```

## 用法

```bash
# 三引擎之一（与前两个引擎同样的两个 SQL 文件 + schema）
metamorphosis verify orig.sql rew.sql --engine lean --rule between-to-eq --sql-dir schema/
# 结果：✓ Equivalent（内核校验，毫秒级——证明是离线一次性的）
#      ? Unproven（定理被内核拒绝：语义缺口或前提缺失）
#      × Unsupported（SPJ 面外）/ × NoProofStrategy（该规则暂无证明策略）
```

可证规则（`--rule` 取值）：`nvl-to-case`、`between-to-eq`、`eliminate-select-star`。

## 语义模型（sqlsem，set 语义薄片）

- 关系 = 列数标签 + `Finset Row`（集合语义，bag 多重性明确在面外）；
- 单元格 = `Option Dom`（NULL = `none`），谓词求值 = `Option Bool` 三值逻辑，
  `Filter` 只保留 `some true`；
- 算子：`Filter / Project / ProjectStar / Join / Union`；表达式白名单：
  四则、`%`、`||`、`NVL`、`CASE WHEN e IS NULL …`；前提以显式定理假设存在
  （`TableOK`、`CellInt`）——这是 Lean 轴相对 SMT 的核心卖点（前提可读可审）。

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
