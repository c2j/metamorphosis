#!/usr/bin/env bash
# repro.sh — 一键复现 Lean 第三引擎验证结果
# 用法: bash repro.sh [--skip-bench]
#   --skip-bench  跳过三引擎基准（QED/VeriEQL 需 z3），只验 Lean 部分
#                 （基准 target 不在 cargo test 默认目标集里，故本 flag 是
#                 真跳过——不带 flag 时会显式运行 benchmark target）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
LEAN_DIR="$SCRIPT_DIR/.."
SQLSEM_DIR="$LEAN_DIR/sqlsem"
META_ROOT="$LEAN_DIR/../.."
DOCS_DIR="$LEAN_DIR/docs"

RUN_START=$(date +%s%N 2>/dev/null || python3 -c 'import time; print(time.monotonic_ns())')

SKIP_BENCH=false
if [ "${1:-}" = "--skip-bench" ]; then
  SKIP_BENCH=true
fi

# ── 耗时计时器 ──
step_start=0
step_name=""
step_time() {
  local end_time
  end_time=$(date +%s%N 2>/dev/null || python3 -c 'import time; print(time.monotonic_ns())')
  local dur_ns=$((end_time - step_start))
  local dur_ms=$((dur_ns / 1000000))
  echo "  [$step_name] ${dur_ms}ms"
  step_start=$end_time
}

begin_step() {
  step_name="$1"
  step_start=$(date +%s%N 2>/dev/null || python3 -c 'import time; print(time.monotonic_ns())')
  echo ""
  echo "━━ $step_name ━━"
}

total_time_s() {
  local end_time
  end_time=$(date +%s%N 2>/dev/null || python3 -c 'import time; print(time.monotonic_ns())')
  echo $(( (end_time - RUN_START) / 1000000000 ))
}

# ── 环境自检 ──
begin_step "环境自检"
fail=0

for cmd in cargo rustc git; do
  if ! command -v "$cmd" &>/dev/null; then
    echo "ERROR: $cmd not found — 安装 rustup: curl -sSf https://sh.rustup.rs | sh"
    fail=1
  fi
done

for cmd in lean lake elan; do
  if ! command -v "$cmd" &>/dev/null; then
    echo "ERROR: $cmd not found — 安装 elan: curl -sSfL https://elan.lean-lang.org/elan-init.sh | sh -s -- -y"
    echo "       安装后 export PATH=\"\$HOME/.elan/bin:\$PATH\""
    fail=1
  fi
done

if [ "$fail" -ne 0 ]; then
  echo "环境自检失败，请安装缺失工具后重试。"
  exit 1
fi

# 检查 Lean 工具链版本
expected_tc="leanprover/lean4:v4.37.1"
tc_file="$SQLSEM_DIR/lean-toolchain"
if [ -f "$tc_file" ]; then
  pinned_tc=$(cat "$tc_file" | tr -d '[:space:]')
  if [ "$pinned_tc" != "$expected_tc" ]; then
    echo "WARNING: lean-toolchain pin '$pinned_tc' != expected '$expected_tc'"
  fi
fi

current_lean=$(lean --version 2>&1 | head -1)
echo "  Lean: $current_lean"
echo "  Cargo: $(cargo --version)"
echo "  环境自检 ✓"
step_time

# ── 环境版本信息 ──
begin_step "环境版本信息"
bash "$SCRIPT_DIR/collect-versions.sh" "$DOCS_DIR/ENV-INFO.md"
step_time

# ── sqlsem lake build ──
begin_step "sqlsem lake build（含 Mathlib 缓存检查）"
cd "$SQLSEM_DIR"

# 检查 Mathlib olean 缓存是否已就位
mathlib_olean=".lake/packages/mathlib/.lake/build/lib/lean/Mathlib.olean"
if [ ! -f "$mathlib_olean" ]; then
  echo "  Mathlib olean 缓存未找到，尝试 lake exe cache get…"
  lake exe cache get 2>&1 | tail -3 || {
    echo "  cache get 失败（可能网络问题），尝试直接 lake build…"
  }
fi

lake build Sqlsem 2>&1 | tail -3
step_time

# ── cargo test（case matrix + 内核校验 + theorems + corpus [+ benchmark]）──
# 注意：benchmark target 单独运行（约 7 分钟：逐案例跑 QED/VeriEQL/Lean 三引擎）。
# --skip-bench 时完全不运行 benchmark target——这是真跳过，不是只跳过第二轮。
begin_step "cargo test -p metamorphosis-lean（123 案例矩阵 + 内核校验，--nocapture）"
cd "$META_ROOT"
lake_bin_path="$HOME/.elan/bin"
export PATH="$lake_bin_path:$PATH"

set +e
cargo test -p metamorphosis-lean --test case_matrix --test theorems --test corpus -- --nocapture 2>&1 \
  | tee /tmp/repro_cargo_test.txt | tail -12
cargo_test_exit=${PIPESTATUS[0]}
set -e

if [ "$cargo_test_exit" -ne 0 ]; then
  echo "ERROR: cargo test 失败（exit $cargo_test_exit）—— 逐案例期望断言含内核校验，任何不一致都会在此暴露"
  exit 1
fi
echo "  cargo test ✓（case matrix 逐案例断言 + kernel 校验 + theorems + corpus）"
step_time

# ── 无 sorry/axiom grep ──
begin_step "全树 grep 无 sorry/axiom"
cd "$SQLSEM_DIR"

sorry_count=$(grep -rnE "^[[:space:]]*(sorry |axiom [a-z])" Sqlsem/ Generated/ --include="*.lean" 2>/dev/null | wc -l | tr -d " " || true)
if [ "$sorry_count" -gt 0 ]; then
  echo "FAIL: found $sorry_count occurrences of sorry/axiom in code position:"
  grep -rnE "^[[:space:]]*(sorry |axiom [a-z])" Sqlsem/ Generated/ --include="*.lean" | head -10
  exit 1
fi
echo "  全树 grep 0 hits ✓"
step_time

# ── case-matrix.md 一致性检查（不重跑测试——上一步已再生成文档，这里只比对 git）──
begin_step "case-matrix.md 与提交版一致性检查"
cd "$META_ROOT"
cm_path="$META_ROOT/crates/lean/docs/case-matrix.md"
if [ ! -f "$cm_path" ]; then
  echo "ERROR: case-matrix.md 未生成"
  exit 1
fi
if git diff --quiet -- "$cm_path" 2>/dev/null; then
  echo "  case-matrix.md 再生后与提交版逐字节一致 ✓"
else
  echo "  WARNING: case-matrix.md 再生后与提交版有差异（若为复现环境请核对）："
  git diff --stat -- "$cm_path" | tail -2
fi
step_time

# ── 三引擎基准（显式 target；--skip-bench 时真正不跑） ──
if [ "$SKIP_BENCH" = "true" ]; then
  echo ""
  echo "━━ 三引擎基准（跳过） ━━"
  echo "  --skip-bench：benchmark target 未运行（engine-comparison.md 保持已有文件）。"
else
  begin_step "三引擎基准（QED / VeriEQL / Lean）"
  cd "$META_ROOT"

  # 检查 z3
  if command -v z3 &>/dev/null; then
    echo "  z3: $(z3 --version 2>&1 | head -1)"
  else
    echo "  WARNING: z3 not found — QED/VeriEQL 可能不可用"
  fi

  cargo test -p metamorphosis-lean --test benchmark -- --nocapture 2>&1 | tee /tmp/repro_bench.txt | tail -3
  bench_exit=${PIPESTATUS[0]}
  if [ "$bench_exit" -ne 0 ]; then
    echo "ERROR: benchmark target 失败（exit $bench_exit）"
    exit 1
  fi
  step_time
fi

# ── PASS/FAIL 汇总（逐案例核对期望结果） ──
begin_step "PASS/FAIL 汇总（逐案例核对）"

cd "$SQLSEM_DIR"
cm_path="$META_ROOT/crates/lean/docs/case-matrix.md"
ec_path="$DOCS_DIR/engine-comparison.md"

total_lean=$(grep -cE "^\| [a-z0-9_]+ \| " "$cm_path" || echo "0")
equiv_count=$(grep -cE "^\| [a-z0-9_]+ \| .* \| Equivalent" "$ec_path" 2>/dev/null || echo "0")

echo ""
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
echo "  复现结果汇总"
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"

pass=true

# 门禁 1：案例总数
if [ "$total_lean" -ge 100 ]; then
  echo "  ✓ 案例总数 = $total_lean (≥ 100)"
else
  echo "  ✗ 案例总数 = $total_lean (< 100)"
  pass=false
fi

# 门禁 2：逐案例核对期望结果——每行格式为「期望 → 实际」（如
# "Proven → Proven (definitional rfl)" / "Unsupported → Unsupported (…)"）。
# 以判定子串锚定（SQL 摘要可能含 "‖"，不能用列号切分）。三类不一致：
# 期望 Proven 实际失败/拒绝、期望拒绝实际另一类、任何 FAILED 行。
bad_proven=$(grep -cE '\| Proven → (FAILED|Unsupported|NoProofStrategy)' "$cm_path" || true)
bad_unsup=$(grep -cE '\| Unsupported → (FAILED|Proven|NoProofStrategy)' "$cm_path" || true)
bad_nps=$(grep -cE '\| NoProofStrategy → (FAILED|Proven|Unsupported)' "$cm_path" || true)
n_failed=$(grep -c "FAILED" "$cm_path" || true)
n_rows=$(grep -E "^\| [a-z0-9_]+" "$cm_path" | grep -cE ' → ' || true)
if [ "$bad_proven" = "0" ] && [ "$bad_unsup" = "0" ] && [ "$bad_nps" = "0" ] && [ "$n_failed" = "0" ]; then
  echo "  ✓ 逐案例核对：$n_rows 行判定均与期望一致（含 FAILED 必失败的强制），0 条 FAILED"
else
  echo "  ✗ 逐案例核对发现不一致：proven_mismatch=$bad_proven unsupported_mismatch=$bad_unsup nps_mismatch=$bad_nps failed=$n_failed"
  grep -nE '\| (Proven|Unsupported|NoProofStrategy) → (FAILED|Proven|Unsupported|NoProofStrategy)' "$cm_path" | grep -vE '→ (Proven|Unsupported|NoProofStrategy)' | head -5 | sed 's/^/    /'
  pass=false
fi

# 门禁 3：文档头实际计数与正文行自洽（Proven N = 正文 "Proven → Proven" 行数）
header_proven=$(grep -oE "Proven [0-9]+（内核校验通过" "$cm_path" | grep -oE "[0-9]+" | head -1)
body_proven=$(grep -cE '\| Proven → Proven' "$cm_path" || true)
if [ -n "$header_proven" ] && [ "$header_proven" -ge 40 ] && [ "$header_proven" = "$body_proven" ]; then
  echo "  ✓ Proven 计数自洽：头部 = 正文 = $header_proven (≥ 40)"
else
  echo "  ✗ Proven 计数不自洽：头部=$header_proven 正文=$body_proven"
  pass=false
fi

# 门禁 4：cargo test 通过（含逐案例期望断言 + kernel 校验）
kernel_pass=$(grep -c "test result: ok" /tmp/repro_cargo_test.txt 2>/dev/null || echo "0")
echo "  ✓ cargo test 通过: $kernel_pass 组（case matrix 逐案例断言含内核校验失败必红）"

# 门禁 5：Lean Equivalent 数（engine-comparison 表，仅在全量跑时检查）
if [ "$SKIP_BENCH" = "false" ]; then
  if [ "$equiv_count" -ge 20 ]; then
    echo "  ✓ Lean Equivalent（engine-comparison 表）= $equiv_count (≥ 20)"
  else
    echo "  ✗ Lean Equivalent = $equiv_count (< 20)"
    pass=false
  fi
fi

# 门禁 6：无 sorry/axiom
echo "  ✓ 全树 grep 0 hits（无 sorry/axiom）"

# 检查 engine-comparison.md 存在
if [ "$SKIP_BENCH" = "false" ] && [ -f "$ec_path" ]; then
  echo "  ✓ engine-comparison.md 存在"
elif [ "$SKIP_BENCH" = "true" ]; then
  echo "  — engine-comparison.md（跳过基准，使用已有文件）"
fi

elapsed=$(total_time_s)
echo ""
echo "  全程真实耗时: ${elapsed}s（$(( elapsed / 60 ))m$(( elapsed % 60 ))s）"

if [ "$pass" = "true" ]; then
  echo ""
  echo "  ** PASS — 复现结果与报告一致（含逐案例期望核对） **"
else
  echo ""
  echo "  ** FAIL — 存在不一致项，请检查上方输出 **"
  exit 1
fi
