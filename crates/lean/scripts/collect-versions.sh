#!/usr/bin/env bash
# collect-versions.sh — 采集环境版本信息写入 ENV-INFO.md
# 用法: bash collect-versions.sh [输出路径]（默认 crates/lean/ENV-INFO.md）
set -euo pipefail

OUT="${1:-}"
if [ -z "$OUT" ]; then
  SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
  OUT="$SCRIPT_DIR/../ENV-INFO.md"
fi

now=$(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null || date '+%Y-%m-%dT%H:%M:%SZ')

# git state is collected BEFORE writing OUT (and OUT itself is excluded from
# the dirty computation): the artifact must record the state of the checkout,
# not its own write. Writing first is what corrupted the committed ENV-INFO
# with the collector's own diffstat (third review, 应改 2).
git_state=""
if command -v git &>/dev/null; then
  repo_root=$(git rev-parse --show-toplevel 2>/dev/null || echo "")
  if [ -n "$repo_root" ]; then
    commit=$(git rev-parse --short HEAD 2>/dev/null || echo "unknown")
    # exclude the output file (any path form) from the dirty set
    dirty_lines=$(git status --porcelain 2>/dev/null | grep -vF "ENV-INFO.md" || true)
    dirty=$(printf '%s\n' "$dirty_lines" | grep -c . || true)
    if [ "$dirty" -gt 0 ]; then
      git_state="- git: $commit (dirty, $dirty files changed — 未提交的本地改动；不含本文件)"
      diffstat=$(git status --porcelain 2>/dev/null | grep -vF "ENV-INFO.md" | cut -c4- | while read -r f; do git diff --stat -- "$f" 2>/dev/null; done | tail -5)
    else
      git_state="- git: $commit (clean)"
    fi
  else
    git_state="- git: not a repository"
  fi
else
  git_state="- git: not available"
fi

cat > "$OUT" << 'HEADER'
# 环境版本信息（ENV-INFO）

> 由 collect-versions.sh 自动生成，用于第三方复现时核对工具链版本。

HEADER

echo "- 采集时间: $now" >> "$OUT"
echo "$git_state" >> "$OUT"
if [ -n "${diffstat:-}" ]; then
  echo "- git diffstat:" >> "$OUT"
  echo '```' >> "$OUT"
  echo "$diffstat" >> "$OUT"
  echo '```' >> "$OUT"
fi

# Lean toolchain
echo ""
echo "## 工具链" >> "$OUT"

if command -v lean &>/dev/null; then
  lean_ver=$(lean --version 2>&1 | head -1)
  echo "- Lean: $lean_ver"
  echo "- Lean: $lean_ver" >> "$OUT"
else
  echo "- Lean: **not found** — 安装: curl -sSfL https://elan.lean-lang.org/elan-init.sh | sh -s -- -y"
  echo "- Lean: **not found**" >> "$OUT"
fi

if command -v lake &>/dev/null; then
  lake_ver=$(lake --version 2>&1 | head -1)
  echo "- Lake: $lake_ver"
  echo "- Lake: $lake_ver" >> "$OUT"
else
  echo "- Lake: **not found**"
  echo "- Lake: **not found**" >> "$OUT"
fi

if command -v elan &>/dev/null; then
  elan_ver=$(elan --version 2>&1 | head -1)
  echo "- Elan: $elan_ver"
  echo "- Elan: $elan_ver" >> "$OUT"
else
  echo "- Elan: **not found**"
  echo "- Elan: **not found**" >> "$OUT"
fi

# Lean toolchain pin (from lean-toolchain file)
script_dir="$(cd "$(dirname "$0")" && pwd)"
tc_file="$script_dir/../sqlsem/lean-toolchain"
if [ -f "$tc_file" ]; then
  tc=$(cat "$tc_file" | tr -d '[:space:]')
  echo "- lean-toolchain pin: $tc"
  echo "- lean-toolchain pin: $tc" >> "$OUT"
fi

# Mathlib rev
mathlib_manifest="$script_dir/../sqlsem/lake-manifest.json"
if [ -f "$mathlib_manifest" ]; then
  mathlib_rev=$(python3 -c "
import json, sys
try:
    m = json.load(open('$mathlib_manifest'))
    for pkg in m.get('packages', []):
        if pkg.get('name') == 'mathlib':
            print(pkg.get('rev', 'unknown')[:12])
            break
except: pass
" 2>/dev/null || echo "unknown")
  echo "- Mathlib rev: $mathlib_rev"
  echo "- Mathlib rev: $mathlib_rev" >> "$OUT"
fi

# Rust toolchain
echo ""
echo "## Rust" >> "$OUT"

if command -v rustc &>/dev/null; then
  rust_ver=$(rustc --version 2>&1)
  echo "- rustc: $rust_ver"
  echo "- rustc: $rust_ver" >> "$OUT"
fi

if command -v cargo &>/dev/null; then
  cargo_ver=$(cargo --version 2>&1)
  echo "- cargo: $cargo_ver"
  echo "- cargo: $cargo_ver" >> "$OUT"
fi

# Z3 (for QED/VeriEQL, optional)
echo ""
echo "## Z3（三引擎基准需要，Lean 最小路径不需要）" >> "$OUT"

if command -v z3 &>/dev/null; then
  z3_ver=$(z3 --version 2>&1 | head -1)
  echo "- z3: $z3_ver"
  echo "- z3: $z3_ver" >> "$OUT"
else
  echo "- z3: not found (QED/VeriEQL 基准跳过)"
  echo "- z3: not found" >> "$OUT"
fi

# OS
echo ""
echo "## 操作系统" >> "$OUT"
os_name=$(uname -s)
os_ver=$(uname -r)
os_arch=$(uname -m)
echo "- OS: $os_name $os_ver ($os_arch)"
echo "- OS: $os_name $os_ver ($os_arch)" >> "$OUT"

echo ""
echo "ENV-INFO written to $OUT"
