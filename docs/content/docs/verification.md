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
- `--bound N`: verification bound, default `2` (VeriEQL engine).
- `-o/--output`: `text` (default) or `json`.
- `--fail-on-inconclusive`: exit with status `2` when the result is inconclusive (`Unknown`/`Timeout`). Off by default.

## Exit codes {#exit-codes}

| Code | Meaning |
|------|---------|
| `0` | `Equivalent` proven — or `Unknown`/`Timeout` while `--fail-on-inconclusive` is off (inconclusive results do not fail the command by default). |
| `1` | `NotEquivalent` proven (a real counterexample exists), or a usage/IO error occurred before verification. |
| `2` | Inconclusive result (`Unknown`/`Timeout`) **with** `--fail-on-inconclusive` set. |

## Modeling boundaries {#modeling-boundaries}

The `qed` engine's embedded Z3 encoding is syntactic, not a full SQL semantics model. The `verieql` engine uses a different bounded algorithm with its own scope (`--bound`). The boundaries below apply to the `qed` engine:

- **Literals**: `String`/`Float` literals are interned by exact value (hex-encoded symbol names — no hashing) and asserted pairwise distinct within one verification run across the two compared queries. Distinctness is per-type and per-run: it does not relate `'1'` (string) to `1.0` (float), nor carry over between separate `verify` invocations.
- **Functions & unknown operators**: `UPPER(x)`, `LOWER(x)`, `LIKE`, etc. encode as uninterpreted constants keyed by their structural payload. Identical calls share one symbol; different calls get different symbols — but **function semantics are not modeled**. Equivalences that depend on function behavior (e.g. `UPPER(x) = UPPER(y)` vs `x = y`) may return `Unknown`/`NotEquivalent`; review those manually.
- **NULL / three-valued logic**: the QED encoding models `NULL` as a single constant and does **not** faithfully encode SQL three-valued logic (`NULL` comparisons, `NOT IN` over nullable columns). Results involving nullable columns are advisory — verify against real data or review manually.

`Equivalent` verdicts on rewrites touching any of the above should be treated with extra scrutiny; `--fail-on-inconclusive` plus human review is the recommended posture for CI gating.

## Confidence model {#confidence}

Verification complements the rule-level `SafetyLevel`/confidence model: Safe rules auto-execute, Conditional rules run after precondition checks, and Manual rules only emit probes. `verify` gives you a proof (or counterexample) that a specific rewrite preserved semantics before you trust it in production.

## Workspace note {#workspace}

`crates/qed` and `crates/verieql` both depend on `z3` with the `vendored` feature, so the solver is compiled in — no system Z3 install required. `cargo build --workspace` covers both.
