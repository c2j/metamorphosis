---
title: Contributing
description: Workspace layout, mandatory coding standards, and test gates for metamorphosis.
weight: 60
---

See [AGENTS.md](https://github.com/c2j/metamorphosis/blob/main/AGENTS.md) and [docs/CONTRIBUTING.md](https://github.com/c2j/metamorphosis/blob/main/docs/CONTRIBUTING.md) for the mandatory standards.

## Workspace layout {#layout}

| Crate | Role |
|-------|------|
| `crates/core` (`metamorphosis-core`) | Engine + abstractions; zero IO deps besides ogsql-parser. |
| `crates/rules` (`metamorphosis-rules`) | 14 built-in rules. |
| `crates/cli` (`metamorphosis-cli`, bin `metamorphosis`) | CLI entry point. |
| `crates/qed` | Z3 SMT equivalence verification. |
| `crates/verieql` | Bounded equivalence verification (no metamorphosis deps). |
| `crates/mcp-server` (`metamorphosis-mcp`) | MCP server, 6 tools. |
| `tests/regress` (`metamorphosis-regress`) | Regression harness (formal proofs + DB execution). |

## Coding standards {#standards}

- Library code uses `thiserror` (not `anyhow`); no `unwrap()` in lib code.
- Max ~600 lines per `.rs` file; entry files ≤200.
- `rustfmt` enforced; `tracing` only for logging; every `unsafe` needs a `SAFETY:` comment.
- Public items need doc comments; `#[non_exhaustive]` on exported types.
- MSRV `rust-version = "1.75"`; commit `Cargo.lock`; no wildcard deps.
- Dependency direction: `cli`/`mcp-server` → `core`/`rules`; `core` never depends on rules/cli.

## Test gates {#tests}

```bash
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo test -p metamorphosis-regress   # regression harness
```

Note: the only CI workflow (`qed-verify.yml`) has path filters — changes under `crates/cli`, `crates/mcp-server`, `crates/verieql`, or `tests/regress` do not trigger it, so run the workspace gates locally.
