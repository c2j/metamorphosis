---
title: Verification
description: Prove semantic equivalence with the qed (Z3 SMT) and verieql (bounded) engines.
weight: 40
---

`metamorphosis verify` checks that a rewritten query returns the same results as the original. Two engines are available via `--engine`:

| Engine | Crate | Approach |
|--------|-------|----------|
| `qed` (default) | `crates/qed` | Translates the SQL query into an SMT formula and proves equivalence with an embedded Z3 solver. Offline — no database needed. |
| `verieql` | `crates/verieql` | Bounded equivalence verification ported from the OOPSLA 2024 algorithm; zero dependence on other metamorphosis crates. |

## Usage {#usage}

```bash
metamorphosis verify original.sql rewritten.sql \
  --schema schema.json \
  --engine qed \
  --bound 2 \
  -o text
```

- Positional args: `original` and `rewritten` SQL files.
- `--schema PATH` / `--sql-dir PATH`: schema source (mutually exclusive).
- `--bound N`: verification bound, default `2`.
- `-o/--output`: `text` (default) or `json`.

## Confidence model {#confidence}

Verification complements the rule-level `SafetyLevel`/confidence model: Safe rules auto-execute, Conditional rules run after precondition checks, and Manual rules only emit probes. `verify` gives you a proof (or counterexample) that a specific rewrite preserved semantics before you trust it in production.

## Workspace note {#workspace}

`crates/qed` and `crates/verieql` both depend on `z3` with the `vendored` feature, so the solver is compiled in — no system Z3 install required. `cargo build --workspace` covers both.
