import Lake
open Lake DSL

/-!
# sqlsem — thin set-semantics SQL relation model for Lean-backed rewrite verification

This library is the semantic target of the `ogsql2lean` emitter (`crates/lean`,
Rust side). It models a deliberately narrow slice of SQL:

* **set semantics** — a relation is a `Finset` of rows (bag multiplicity is
  out of scope; see the umbrella-repo `docs/lean-sql-equivalence-research.md` §7),
* **nullable columns** — a cell is `Option Dom`, i.e. SQL NULL is `none`,
* **three-valued logic** — predicates evaluate to `Option Bool` and a row is
  kept by `Filter` only when the predicate evaluates to `some true`,
* **SPJ + UNION** — Filter / Project / Join / Union, no aggregation,
  no ORDER BY / LIMIT (uninterpreted, out of scope for the thin slice).

The model shape follows SeQLean (arXiv 2611.33181) at a sketch level
(`TypedRelation` = typed column labels + `Finset` rows), but the code here is
written from scratch: the LeanDatabase repository has no license and is used
only as prior art, never vendored.

Mathlib is pinned per the thin-slice plan (§10 step 1: "lake + 钉 Mathlib 版本");
the Lean toolchain is pinned in `lean-toolchain`. Generated per-verification
modules are written under `Generated/` (gitignored) and type-checked with
`lake env lean`.
-/

package sqlsem

require mathlib from git
  "https://github.com/leanprover-community/mathlib4" @ "v4.37.1"

@[default_target]
lean_lib Sqlsem
