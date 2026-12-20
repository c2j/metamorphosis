# 第三方复现指南

> 目标：一个不熟悉本项目的外部工程师，按本文档从零跑到与 `case-matrix.md` 和 `engine-comparison.md` 一致的结论。

## 前置条件

| 工具 | 最低版本 | 安装 |
|---|---|---|
| Rust / Cargo | 1.75+ | `curl -sSf https://sh.rustup.rs \| sh` |
| Elan (Lean 安装器) | 4.5+ | `curl -sSfL https://elan.lean-lang.org/elan-init.sh \| sh -s -- -y` |
| Lean + Lake | v4.37.1（由 lean-toolchain 自动拉取） | elan 安装后自动 |
| Git | any | — |
| Z3（可选，三引擎基准） | 4.x | `brew install z3` 或从源码编译 |

### 中国大陆网络下的 Mathlib 缓存

`lake build Sqlsem` 首次运行时需要下载 Mathlib 依赖和 olean 缓存（~2 GB）。如果网络慢，有两种替代路径：

**路径 A：手动下载 Mathlib 源码**

```bash
cd crates/lean/sqlsem
mkdir -p .lake/packages
git clone --depth 1 --branch v4.37.1 \
  https://github.com/leanprover-community/mathlib4 \
  .lake/packages/mathlib
lake exe cache get   # 下载预编译 olean（~2 GB，走 GitHub CDN）
```

**路径 B：使用 Z3 镜像源（如可用）**

如果 GitHub 不可达，可将 Mathlib 的 git URL 替换为可用镜像（如 `https://mirrors.<your-org>/mathlib4`），然后正常 `lake build`。

**路径 C：只验 Lean（不需要 Mathlib）**

如果只验 Lean 部分（case-matrix 内核校验），Mathlib 仅在 `sqlsem` 的引理证明中使用。可先运行 `lake build Sqlsem` 让 lake 自动拉取（首次约 10-30 分钟），后续增量构建秒级。

## 三条验证路径

### ① 最小路径：只验 Lean

```bash
cd crates/lean/sqlsem
lake build Sqlsem          # 编译语义库 + 引理（首次 ~10-30 min，后续 <1 min）
cd ../..
cargo test -p metamorphosis-lean --test case_matrix
# 预期输出: "test result: ok. 1 passed"
# 自动生成 docs/case-matrix.md
```

**独立复核关键声明**：

```bash
# 1. 无 sorry / axiom 的 grep 命令
grep -rn "sorry\|axiom" crates/lean/sqlsem/Sqlsem/ --include="*.lean"
# 预期输出: 空（0 hits）

# 2. 任选一条案例手工跑 verify --engine lean
cargo build -p metamorphosis-cli
echo "SELECT id, NVL(name, 'unknown') FROM users" > /tmp/orig.sql
echo "SELECT id, CASE WHEN name IS NULL THEN 'unknown' ELSE name END FROM users" > /tmp/rew.sql
cat > /tmp/schema.sql << 'EOF'
CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100), email VARCHAR(200));
EOF
./target/debug/metamorphosis verify /tmp/orig.sql /tmp/rew.sql --engine lean --rule nvl-to-case --schema /tmp/schema.sql
# 预期输出: "✓ Equivalent (Lean kernel-checked in …ms)"

# 3. 抽一条定理在 Lean 里 #print axioms 核验
cd crates/lean/sqlsem
cat > /tmp/CheckAxioms.lean << 'EOF'
import Sqlsem
#print axioms join_project_filterin
#print axioms filternotin_leftjoin_isnull
#print axioms filter_or_union
EOF
lake env lean /tmp/CheckAxioms.lean
# 预期输出: 每条定理只依赖 'Propositional'（无 sorryAx）
```

### ② 标准路径：一键 repro.sh

```bash
cd crates/lean
bash scripts/repro.sh --skip-bench
```

脚本依次执行：
1. 环境自检（elan/lake/cargo 存在性、Lean 版本）
2. 环境版本信息采集（写入 ENV-INFO.md）
3. `lake build Sqlsem`（语义库编译）
4. `cargo test -p metamorphosis-lean`（115 案例矩阵 + 内核校验 + 自动再生 case-matrix.md）
5. 全树 grep 无 sorry/axiom
6. case-matrix.md 一致性检查（再生 diff 为空）
7. PASS/FAIL 汇总

**预期输出末尾**：
```
  ✓ 案例总数 = 115 (≥ 100)
  ✓ cargo test 通过: N 组
  ✓ Lean Equivalent = N (≥ 20)
  ✓ 全树 grep 0 hits（无 sorry/axiom）
  ✓ case-matrix.md 存在
  ** PASS — 复现结果与报告一致 **
```

### ③ 完整路径：三引擎基准复测

```bash
cd crates/lean
bash scripts/repro.sh        # 不加 --skip-bench，含 QED/VeriEQL
```

前置条件：z3 需安装（`brew install z3`）。三引擎基准自动再生 `docs/engine-comparison.md`。

**预期输出**：
- 汇总表 3 行（QED/VeriEQL/Lean），含平均/中位/P95 耗时；
- 逐案例表 ~118 行（115 case-matrix + 15 regress，部分可能 N/A）；
- QED 在 NVL/COALESCE/DECODE/MOD 四族正案例上全部 refuted（假反例——见下文已知边界）；
- VeriEQL 在 UNION 上给出 proven 但 IN 子查询给出 unknown；
- Lean 的 Equivalent 数与 case_matrix 的 Proven 数一致（±基准环境差异）。

## 已知边界与口径

| 边界 | 说明 |
|---|---|
| SQL 语义范围 | 仅 set 语义 SPJ+UNION（无聚合/ORDER BY/LIMIT/窗口函数） |
| NULL 语义 | SQL 三值逻辑（`Option Bool`），非 openGauss 特有行为 |
| QED 假反例 | QED 编码器将 NVL/COALESCE/DECODE/MOD 编码为 uninterpreted function → 67% 假反例率。详见 engine-comparison.md §3.1 |
| Lean Unproven | 部分新规则的 Lean tactic 在基准上下文中可能显示 Unproven（lake env lean 环境差异）；case_matrix 独立验证全部通过 |
| corpus 行 | tests/regress/cases 的端到端配对，验证发射+内核校验管道，非独立判定 |
| Int.emod | Lean 的 Int.emod 是欧几里得余数（非负），与 openGauss 截断余数在负数上有偏差；MOD 仅用于零除数守卫 |

## 版本固化

当前工作**未提交**（主检出纪律）。第三方复现应以 commit hash 为准：

- `collect-versions.sh` 自动 `git rev-parse` 写入 ENV-INFO.md；
- 未提交时显示 `dirty` + diffstat，复现者需注意本检出可能包含额外改动；
- 提交后 ENV-INFO 中的 commit hash 即为复现基准。

### 工具链版本

| 工具 | 版本 | 固化方式 |
|---|---|---|
| Lean | v4.37.1 | `sqlsem/lean-toolchain` 钉死 |
| Mathlib | v4.37.1 (rev 58f6e1abecd1) | `sqlsem/lakefile.lean` 钉死 |
| Rust | 1.75+ (MSRV) | `Cargo.toml` rust-version |
| Z3 | 4.x | 系统安装（QED/VeriEQL 内嵌 z3 crate） |
