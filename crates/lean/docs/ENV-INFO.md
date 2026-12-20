# 环境版本信息（ENV-INFO）

> 由 collect-versions.sh 自动生成，用于第三方复现时核对工具链版本。

- 采集时间: 2026-12-20T14:52:46Z
 crates/lean/src/runner.rs            |  37 +++++-
 crates/lean/tests/benchmark.rs       | 105 ++++++++++++++--
 crates/lean/tests/case_matrix.rs     | 185 +++++++++++++++++++++------
 crates/lean/tests/common/mod.rs      |  12 +-
 13 files changed, 739 insertions(+), 312 deletions(-)
```
## 工具链
- Lean: Lean (version 4.37.1, arm64-apple-darwin24.6.0, commit 6be762c4573d467cf3159beda61a8e74cc269a36, Release)
- Lake: Lake version 5.0.0-src+6be762c (Lean version 4.37.1)
- Elan: elan 4.5.0 (36ddaff58 2026-11-30)
- lean-toolchain pin: leanprover/lean4:v4.37.1
- Mathlib rev: 58f6e1abecd1
## Rust
- rustc: rustc 1.100.0 (0ef1bc386 2026-11-09)
- cargo: cargo 1.100.0 (3acc79c0c 2026-11-05)
## Z3（三引擎基准需要，Lean 最小路径不需要）
- z3: Z3 version 4.15.4 - 64 bit
## 操作系统
- OS: Darwin 27.2.0 (arm64)
