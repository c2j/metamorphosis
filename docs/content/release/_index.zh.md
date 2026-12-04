---
title: 版本说明
description: Metamorphosis 发布说明与源码构建方式。
---

Metamorphosis 当前以 Cargo workspace 形式分发——从源码构建：

```bash
cargo build --workspace
```

workspace 各 crate 版本为 `0.2.3`（见各 `crates/*/Cargo.toml`）。`metamorphosis` 二进制随 `metamorphosis-cli` 提供；MCP 服务器为 `metamorphosis-mcp` 二进制 / `metamorphosis mcp` 子命令。

已发布的产物请查看 [GitHub Releases](https://github.com/c2j/metamorphosis/releases)。
