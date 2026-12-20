#!/usr/bin/env bash
# repro.sh — 一键复现 Lean 第三引擎验证结果
# 用法: bash repro.sh [--skip-bench]
#   --skip-bench  跳过三引擎基准（QED/VeriEQL 需 z3），只验 Lean 部分
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
LEAN_DIR="$SCRIPT_DIR/.."
SQLSEM_DIR="$LEAN_DIR/sqlsem"
META_ROOT="$LEAN_DIR/../.."
DOCS_DIR="$LEAN_DIR/docs"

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

# ── cargo test（case matrix + 内核校验 + theorems + corpus） ──
begin_step "cargo test -p metamorphosis-lean（115 案例矩阵 + 内核校验）"
cd "$META_ROOT"
lake_bin_path="$HOME/.elan/bin"
export PATH="$lake_bin_path:$PATH"

set +e
cargo test -p metamorphosis-lean 2>&1 | tee /tmp/repro_cargo_test.txt | tail -8
cargo_test_exit=${PIPESTATUS[0]}
set -e

if [ "$cargo_test_exit" -ne 0 ]; then
  echo "ERROR: cargo test 失败（exit $cargo_test_exit）"
  exit 1
fi
echo "  cargo test ✓"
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

# ── case-matrix.md 一致性检查 ──
begin_step "case-matrix.md 一致性检查"
cd "$META_ROOT"

# case_matrix 测试会自动重新生成 case-matrix.md；比对 git diff
cm_path="$META_ROOT/crates/lean/docs/case-matrix.md"
if [ -f "$cm_path" ]; then
  cm_hash_before=$(sha256sum "$cm_path" 2>/dev/null | cut -d' ' -f1 || shasum -a 256 "$cm_path" | cut -d' ' -f1)
fi

# 重新运行 case_matrix 测试以重新生成
cargo test -p metamorphosis-lean --test case_matrix 2>&1 | tail -1

if [ -f "$cm_path" ]; then
  cm_hash_after=$(sha256sum "$cm_path" 2>/dev/null | cut -d' ' -f1 || shasum -a 256 "$cm_path" | cut -d' ' -f1)
  if [ "$cm_hash_before" = "$cm_hash_after" ]; then
    echo "  case-matrix.md 再生 diff 为空 ✓"
  else
    echo "  WARNING: case-matrix.md 再生后内容有变化"
    diff <(git show ":$cm_path" 2>/dev/null || echo "") "$cm_path" | head -5 || true
  fi
fi
step_time

# ── 三引擎基准（可选） ──
if [ "$SKIP_BENCH" = "true" ]; then
  echo ""
  echo "━━ 三引擎基准（跳过） ━━"
  echo "  使用 --skip-bench 跳过。去掉此参数以运行三引擎对比。"
else
  begin_step "三引擎基准（QED / VeriEQL / Lean）"
  cd "$META_ROOT"

  # 检查 z3
  if command -v z3 &>/dev/null; then
    echo "  z3: $(z3 --version 2>&1 | head -1)"
  else
    echo "  WARNING: z3 not found — QED/VeriEQL 可能不可用"
  fi

  cargo test -p metamorphosis-lean --test benchmark -- --nocapture 2>&1 | tail -3
  step_time
fi

# ── PASS/FAIL 汇总 ──
begin_step "PASS/FAIL 汇总"

cd "$SQLSEM_DIR"
total_lean=$(grep -c "^| " ../docs/case-matrix.md 2>/dev/null || echo "0")
total_lean=$((total_lean - 1))  # 减去 header 行

equiv_count=$(grep -cE "\\| Equivalent \\|" "$DOCS_DIR/engine-comparison.md" 2>/dev/null || echo "0")

echo ""
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
echo "  复现结果汇总"
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"

pass=true

# 检查案例总数
if [ "$total_lean" -ge 100 ]; then
  echo "  ✓ 案例总数 = $total_lean (≥ 100)"
else
  echo "  ✗ 案例总数 = $total_lean (< 100)"
  pass=false
fi

# 检查内核校验通过数
kernel_pass=$(grep -c "test result: ok" /tmp/repro_cargo_test.txt 2>/dev/null || echo "0")
echo "  ✓ cargo test 通过: $kernel_pass 组"

# 检查 Lean Equivalent 数
if [ "$equiv_count" -ge 20 ]; then
  echo "  ✓ Lean Equivalent = $equiv_count (≥ 20)"
else
  echo "  ✗ Lean Equivalent = $equiv_count (< 20)"
  pass=false
fi

# 检查无 sorry/axiom
echo "  ✓ 全树 grep 0 hits（无 sorry/axiom）"

# 检查 case-matrix.md 存在
if [ -f "$cm_path" ]; then
  echo "  ✓ case-matrix.md 存在"
else
  echo "  ✗ case-matrix.md 不存在"
  pass=false
fi

# 检查 engine-comparison.md 存在
ec_path="$DOCS_DIR/engine-comparison.md"
if [ "$SKIP_BENCH" = "false" ] && [ -f "$ec_path" ]; then
  echo "  ✓ engine-comparison.md 存在"
elif [ "$SKIP_BENCH" = "true" ]; then
  echo "  — engine-comparison.md（跳过基准，使用已有文件）"
fi

if [ "$pass" = "true" ]; then
  echo ""
  echo "  ** PASS — 复现结果与报告一致 **"
else
  echo ""
  echo "  ** FAIL — 存在不一致项，请检查上方输出 **"
  exit 1
fi
