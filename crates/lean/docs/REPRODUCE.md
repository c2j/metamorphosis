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
# 预期输出: 仅 2 条注释命中（`documented axiom` 字样，均为对建模边界的诚实
# 标注，非代码位置的 sorry/axiom）：
#   Sqlsem/Basic.lean:…   DuckDB concat 行为是 spinduck 实证的 documented axiom
#   Sqlsem/Lemmas.lean:…  concatA_concatDd_eval 同上
# 代码位置（theorem/def 中的 sorry、axiom 声明）为 0 hits；
# repro.sh 的门禁用 `grep -rnE "^[[:space:]]*(sorry |axiom [a-z])"`，预期 0 hits

# 2. 任选一条案例手工跑 verify --engine lean
cargo build -p metamorphosis-cli
echo "SELECT id, NVL(name, 'unknown') FROM users" > /tmp/orig.sql
echo "SELECT id, CASE WHEN name IS NULL THEN 'unknown' ELSE name END FROM users" > /tmp/rew.sql
cat > /tmp/schema.sql << 'EOF'
CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100), email VARCHAR(200));
EOF
./target/debug/metamorphosis verify /tmp/orig.sql /tmp/rew.sql --engine lean --rule nvl-to-case --schema /tmp/schema.sql
# 预期输出: "✓ Equivalent (Lean kernel-checked in …ms)"
# --schema 契约（三引擎一致）：接受 schema JSON（{"users": {"id": "INTEGER", …}}，
# 列序按 schema 声明序（插入序），与 QED/VeriEQL 同一格式）或 DDL 文本（按首字符自动识别）；
# JSON/DDL 解析失败会显式报错并以退出码 1 终止，不会静默吞掉。

# 3. 抽一条定理在 Lean 里 #print axioms 核验
cd crates/lean/sqlsem
cat > /tmp/CheckAxioms.lean << 'EOF'
import Sqlsem
open Sqlsem
#print axioms join_project_filterin
#print axioms filternotin_leftjoin_isnull
#print axioms filter_or_union
EOF
lake env lean /tmp/CheckAxioms.lean
# 预期输出（每条形如）:
#   'Sqlsem.join_project_filterin' depends on axioms: [propext, Classical.choice, Quot.sound]
# 即仅依赖 Lean 标准公理（propext / Classical.choice / Quot.sound），
# 无 sorryAx——若出现 sorryAx 说明证明被替换成了 sorry。
# 注意：`open Sqlsem` 必须保留——定理名在 Sqlsem 命名空间内，缺 open 会报
# unknown constant；若根模块尚未 lake build，先跑一次 lake build Sqlsem。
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
4. `cargo test -p metamorphosis-lean --test case_matrix --test theorems --test corpus -- --nocapture`
   （123 案例 = 108 案例矩阵 + 15 corpus 逐案例期望断言 + 内核校验 + theorems + corpus 发射率打印；自动再生 case-matrix.md。
   **`--skip-bench` 在此真正跳过基准**——benchmark target 不在该命令的目标集里）
5. 全树 grep 无 sorry/axiom
6. case-matrix.md 与提交版一致性检查（git diff 比对，不重跑测试）
7. PASS/FAIL 汇总——**逐案例核对期望结果**：每行格式「期望 → 实际」，任何 FAILED 行
   （内核失败）或期望/实际类型错配行都会使脚本 FAIL，而非被总数掩盖；头部 Proven 计数
   必须与正文行自洽
8. （仅不带 `--skip-bench` 时）`cargo test -p metamorphosis-lean --test benchmark`——
   三引擎基准，单独 target 显式运行（约 7 分钟，逐案例跑 QED/VeriEQL/Lean），再生
   engine-comparison.md
9. 结尾打印全程真实耗时

**实测耗时参考**（Apple Silicon, 12-core, Mathlib 缓存命中）：
- `--skip-bench`：约 5-6 分钟（case matrix 47 条内核校验 ~3.5s/条 占大头）；
- 全量（含基准）：约 12-15 分钟。脚本末尾打印本次实际耗时。

**预期输出末尾**：
```
  ✓ 案例总数 = 123 (≥ 100)
  ✓ 逐案例核对：123 行判定均与期望一致（含 FAILED 必失败的强制），0 条 FAILED
  ✓ Proven 计数自洽：头部 = 正文 = 47 (≥ 40)
  ✓ cargo test 通过: 3 组（case matrix 逐案例断言含内核校验失败必红）
  ✓ 全树 grep 0 hits（无 sorry/axiom）
  全程真实耗时: NNNs
  ** PASS — 复现结果与报告一致（含逐案例期望核对） **
```

### ③ 完整路径：三引擎基准复测

```bash
cd crates/lean
bash scripts/repro.sh        # 不加 --skip-bench，含 QED/VeriEQL
```

前置条件：z3 需安装（`brew install z3`）。三引擎基准自动再生 `docs/engine-comparison.md`。

**预期输出**：
- 汇总表 3 行（QED/VeriEQL/Lean），含平均/中位/P95 耗时；
- 逐案例表 123 行（108 case-matrix + 15 regress）；
- QED 在 NVL/COALESCE/DECODE/MOD/concat 五族正案例上全部 refuted（假反例——这是 QED
  **已文档化**的 uninterpreted-function 建模边界的实证量化，非新发现；假反例率按多口径
  实算见 engine-comparison.md §4.1）；
- VeriEQL 在 UNION 上给出 proven 但 IN 子查询给出 unknown；
- Lean 列的 Equivalent 数 = 54（47 条 case-matrix Proven + 7 条 corpus Program；engine-comparison 表含 corpus 行）；
  definitional-rfl 类规则的行带 `(definitional rfl)` 限定，引用时不可当作实质语义等价。

## 已知边界与口径

| 边界 | 说明 |
|---|---|
| SQL 语义范围 | 仅 set 语义 SPJ+UNION（无聚合/ORDER BY/LIMIT/窗口函数） |
| NULL 语义 | SQL 三值逻辑（`Option Bool`），非 openGauss 特有行为 |
| QED 假反例 | QED 编码器将 NVL/COALESCE/DECODE/MOD 等函数编码为 uninterpreted constant（**QED crate 文档已载明的建模边界**），本次工作对该边界做了首次系统性实证量化；假反例率按 §4.1 多口径实算（分子/分母显式），不使用单一百分比 |
| 证明深度 | 11 条可证规则分三级：实质语义定理 6 / 定义展开引理 2 / 定义性 rfl 3（详见 README 分级表与 case-matrix.md 头部标注） |
| corpus 行 | tests/regress/cases 的端到端 orig/rew 配对：每对发射并记录结构化判定（Program / 具名拒绝），测试断言每对都跑通且判定被记录 |
| Int.emod | Lean 的 Int.emod 是欧几里得余数（非负），与 openGauss 截断余数在负数上有偏差；MOD 仅用于零除数守卫 |

## 版本固化

第三方复现应以 commit hash 为准：

- `collect-versions.sh` 自动 `git rev-parse` 写入 ENV-INFO.md（该文件已入库，随每次
  再生更新提交）；
- 检出含未提交改动时显示 `dirty` + diffstat，复现者需注意本检出可能包含额外改动；
- 提交后 ENV-INFO 中的 commit hash 即为复现基准。

### 工具链版本

| 工具 | 版本 | 固化方式 |
|---|---|---|
| Lean | v4.37.1 | `sqlsem/lean-toolchain` 钉死 |
| Mathlib | v4.37.1 (rev 58f6e1abecd1) | `sqlsem/lakefile.lean` 钉死 |
| Rust | 1.75+ (MSRV) | `Cargo.toml` rust-version |
| Z3 | 4.x | 系统安装（QED/VeriEQL 内嵌 z3 crate） |
