---
title: 贡献指南
description: metamorphosis 的 workspace 结构、强制编码规范与测试门禁。
weight: 60
---

强制规范详见 [AGENTS.md](https://github.com/c2j/metamorphosis/blob/main/AGENTS.md) 与 [docs/CONTRIBUTING.md](https://github.com/c2j/metamorphosis/blob/main/docs/CONTRIBUTING.md)。

## Workspace 结构 {#layout}

| Crate | 作用 |
|-------|------|
| `crates/core`（`metamorphosis-core`） | 引擎与抽象层；除 ogsql-parser 外零 IO 依赖。 |
| `crates/rules`（`metamorphosis-rules`） | 14 个内置规则。 |
| `crates/cli`（`metamorphosis-cli`，二进制 `metamorphosis`） | CLI 入口。 |
| `crates/qed` | Z3 SMT 等价性验证。 |
| `crates/verieql` | 有界等价性验证（无 metamorphosis 依赖）。 |
| `crates/mcp-server`（`metamorphosis-mcp`） | MCP 服务器，6 个工具。 |
| `tests/regress`（`metamorphosis-regress`） | 回归 harness（形式化证明 + DB 执行双验证）。 |

## 编码规范 {#standards}

- 库代码只用 `thiserror`（不用 `anyhow`）；lib 中禁止 `unwrap()`。
- 每个 `.rs` 文件约 600 行以内；入口文件 ≤200 行。
- 强制 `rustfmt`；日志只用 `tracing`；每个 `unsafe` 块必须有 `SAFETY:` 注释。
- 公开 item 需要文档注释；导出的类型/枚举加 `#[non_exhaustive]`。
- MSRV `rust-version = "1.75"`；提交 `Cargo.lock`；禁止通配依赖版本。
- 依赖方向：`cli`/`mcp-server` → `core`/`rules`；`core` 不得依赖 rules/cli。

## 测试门禁 {#tests}

```bash
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo test -p metamorphosis-regress   # 回归 harness
```

注意：唯一的 CI 工作流（`qed-verify.yml`）带路径过滤——`crates/cli`、`crates/mcp-server`、`crates/verieql`、`tests/regress` 下的改动不会触发它，这些路径的门禁需在本地完整跑一遍。
