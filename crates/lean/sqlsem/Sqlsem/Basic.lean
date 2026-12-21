/-
Copyright (c) 2026 GaussDB Heptadecagon contributors. Released under MIT OR Apache-2.0.

Sqlsem.Basic — core semantic model of the verified SQL slice.

Design notes (see the umbrella-repo file `docs/lean-sql-equivalence-research.md`
§6 / §10 — it lives in the GaussDB_Heptadecagon repo, not in this one):

* **Set semantics.** A relation is a `Finset` of rows; duplicate rows collapse.
  Bag (multiset) semantics are explicitly out of scope for the thin slice.
* **Nullability.** Every cell is `Option Dom`; SQL NULL is `none`.
* **Three-valued logic.** Predicates evaluate to `Option Bool`; `Filter` keeps
  a row only when its predicate evaluates to `some true` (SQL's
  `WHERE`-is-true discipline).
* **SPJ + UNION.** `Filter` / `Project` / `Join` / `Union` / `ProjectStar`.
  No aggregation, window functions, ORDER BY, or LIMIT: those are modeled as
  unsupported by the emitter rather than given a fake semantics here.
* **`ProjectStar`.** Models `SELECT *` under a fixed schema column order: the
  identity projection. The rewrite `eliminate-select-star` then becomes the
  theorem `Project (full column list) R = ProjectStar R` (see `Sqlsem.Lemmas`).

NOTE: since the Lean 4.37 module-system refactor, `Finset` itself lives in
Mathlib (`Mathlib.Data.Finset.Defs`), so even this file imports Mathlib.

Type fidelity caveats (documented, accepted for the thin slice):

* Arithmetic / numeric comparison (`cmp3`, `num2`) is defined only for
  `Dom.int` operands; non-integer operands evaluate to unknown (`none`),
  which differs from openGauss behavior (implicit cast attempt / error).
* `eq3` is type-strict: values of different kinds are *not* equal
  (`some false` is never produced for mixed kinds, they yield unknown).
  openGauss would attempt casts; the model refuses instead.
-/
import Mathlib.Data.Finset.Basic
import Mathlib.Data.Finset.Prod
import Mathlib.Data.List.GetD

namespace Sqlsem

/-- Scalar domain of a non-null SQL cell value. -/
inductive Dom where
  /-- Integer value (INTEGER / BIGINT columns). -/
  | int : Int → Dom
  /-- String value (VARCHAR / CHAR / TEXT columns). -/
  | str : String → Dom
  /-- Boolean value. -/
  | bool : Bool → Dom
deriving DecidableEq, Repr

/-- A row is a list of nullable cells; row position i is column i. -/
abbrev Row := List (Option Dom)

/-- A typed relation: fixed column count + a finite set of rows (set semantics). -/
structure TypedRelation where
  /-- Number of columns (schema label; names are irrelevant to set semantics). -/
  cols : Nat
  /-- The set of rows. Every row is expected to have `cols` cells;
    conformance is carried by the `TableOK` premise of a theorem, not by
    the structure (keeps operators total). -/
  rows : Finset Row

/-- `true` iff the cell is a non-null integer. Schema INTEGER columns yield
  this premise for numeric rewrites (e.g. `between-to-eq`). -/
def CellInt (c : Option Dom) : Prop :=
  match c with
  | some (.int _) => True
  | _ => False

/-- Schema conformance premise: the relation has `n` columns and every row
  has exactly `n` cells. This is the emitted "schema premise" of a theorem. -/
def TableOK (R : TypedRelation) (n : Nat) : Prop :=
  R.cols = n ∧ ∀ r ∈ R.rows, r.length = n

/-! ## Three-valued logic primitives -/

/-- SQL three-valued AND. -/
def and3 : Option Bool → Option Bool → Option Bool
  | some false, _ => some false
  | _, some false => some false
  | some true, some true => some true
  | _, _ => none

/-- SQL three-valued OR. -/
def or3 : Option Bool → Option Bool → Option Bool
  | some true, _ => some true
  | _, some true => some true
  | some false, some false => some false
  | _, _ => none

/-- SQL three-valued NOT. -/
def not3 : Option Bool → Option Bool
  | some b => some (!b)
  | none => none

/-- NULL test on a cell: `some true` exactly for NULL cells (never unknown). -/
def isNullOf : Option Dom → Option Bool
  | none => some true
  | some _ => some false

/-! ## Value expressions -/

/-- Type-strict equality on optional cells; NULL or mixed kinds give unknown. -/
def eq3 : Option Dom → Option Dom → Option Bool :=
  fun x y =>
    match x, y with
    | some (.int i), some (.int j) => some (decide (i = j))
    | some (.str s), some (.str t) => some (decide (s = t))
    | some (.bool a), some (.bool b) => some (decide (a = b))
    | _, _ => none

/-- Binary integer operation on optional cells; non-int or NULL operands give
  unknown (`none`). -/
def num2 (x y : Option Dom) (f : Int → Int → Int) : Option Dom :=
  match x, y with
  | some (.int i), some (.int j) => some (.int (f i j))
  | _, _ => none

/-- String concatenation on optional cells; NULL or non-string operand gives
  unknown (`none`). -/
def str2 : Option Dom → Option Dom → Option Dom :=
  fun x y =>
    match x, y with
    | some (.str s), some (.str t) => some (.str (s ++ t))
    | _, _ => none

/-- Numeric comparison on optional cells; non-int or NULL operand gives
  unknown (`none`). -/
def cmp3 (f : Int → Int → Bool) : Option Dom → Option Dom → Option Bool :=
  fun x y =>
    match x, y with
    | some (.int i), some (.int j) => some (f i j)
    | _, _ => none

/-- A-mode `||` on optional cells: NULL contributes the empty string;
  non-string operands give unknown (`none`, documented cast gap). -/
def strA2 : Option Dom → Option Dom → Option Dom
  | some (.str s), some (.str t) => some (.str (s ++ t))
  | none, some (.str t) => some (.str t)
  | some (.str s), none => some (.str s)
  | none, none => some (.str "")
  | _, _ => none

/-- A value expression evaluates to an optional cell value. -/
inductive VExpr where
  /-- Column reference by 0-based index. -/
  | col : Nat → VExpr
  /-- Non-null literal. -/
  | lit : Dom → VExpr
  /-- SQL NULL literal (evaluates to NULL everywhere). -/
  | nullLit : VExpr
  /-- `a + b` (integer). -/
  | add : VExpr → VExpr → VExpr
  /-- `a - b` (integer). -/
  | sub : VExpr → VExpr → VExpr
  /-- `a * b` (integer). -/
  | mul : VExpr → VExpr → VExpr
  /-- `a % b` (integer). **Fidelity caveat:** Lean's `Int.emod` is Euclidean
    (remainder always non-negative), while openGauss/Oracle `MOD` is truncated
    (sign follows the dividend); negative dividends therefore diverge from the
    real engine. MOD is defined here but unused by the proven theorems —
    a faithful truncated variant is P1 work. -/
  | mod : VExpr → VExpr → VExpr
  /-- `a || b` string concatenation (NULL-propagating; the standard form). -/
  | concat : VExpr → VExpr → VExpr
  /-- `NVL(a, b)`: first non-null of `a`, `b`. -/
  | nvl : VExpr → VExpr → VExpr
  /-- `CASE WHEN a IS NULL THEN t ELSE f END` (the IS-NULL CASE shape the
    `nvl-to-case` rule produces; arbitrary-f is allowed so the emitter can
    translate *wrong* rewrites too — the proof layer then refuses them).
    Evaluation goes through the same NULL test the predicate layer uses
    (`isNullOf`), so the `nvl-to-case` theorem has genuine 3VL content. -/
  | caseWhen : VExpr → VExpr → VExpr → VExpr
  /-- Searched-equality CASE: `CASE WHEN s = w THEN t ELSE f END` with the
    3VL equality (`eq3`) — a NULL subject or NULL pattern gives unknown,
    hence the else branch. Covers both DECODE (within the non-NULL-pattern
    fragment) and simple CASE (the emitter lowers both to this chain). -/
  | caseEq : VExpr → VExpr → VExpr → VExpr → VExpr
  /-- A-mode (openGauss/Oracle) `a || b`: NULL is treated as the empty
    string. Distinct from `concat` (standard, NULL-propagating). -/
  | concatA : VExpr → VExpr → VExpr
  /-- DuckDB `concat(a, b)`: NULL is treated as the empty string. This is the
    *documented axiom* of the `‖→concat` alignment rewrite: the DuckDB
    behavior was established by spinduck's probes (rewrite-rules.toml
    verified entries), not proven from anything deeper. -/
  | concatDd : VExpr → VExpr → VExpr
  /-- A-mode `MOD(a, b)`: `MOD(n, 0) = n` (openGauss/Oracle), otherwise the
    truncated remainder. **Fidelity caveat:** Lean's `Int.emod` is Euclidean
    (non-negative remainder) and differs from truncated MOD for negative
    dividends; nonzero divisors are outside the proven theorems (only the
    `MOD(n, 0) → n` guard is theorem-backed). -/
  | modA : VExpr → VExpr → VExpr

/-- Evaluate a value expression against a row. -/
def evalVe : VExpr → Row → Option Dom
  | .col i, r => r.getD i none
  | .lit d, _ => some d
  | .nullLit, _ => none
  | .add a b, r => num2 (evalVe a r) (evalVe b r) (· + ·)
  | .sub a b, r => num2 (evalVe a r) (evalVe b r) (· - ·)
  | .mul a b, r => num2 (evalVe a r) (evalVe b r) (· * ·)
  | .mod a b, r => num2 (evalVe a r) (evalVe b r) (· % ·)
  | .concat a b, r => str2 (evalVe a r) (evalVe b r)
  | .nvl a b, r =>
      match evalVe a r with
      | some v => some v
      | none => evalVe b r
  | .caseWhen a t f, r =>
      match isNullOf (evalVe a r) with
      | some true => evalVe t r
      | _ => evalVe f r
  | .caseEq s w t f, r =>
      match eq3 (evalVe s r) (evalVe w r) with
      | some true => evalVe t r
      | _ => evalVe f r
  | .concatA a b, r => strA2 (evalVe a r) (evalVe b r)
  | .concatDd a b, r => strA2 (evalVe a r) (evalVe b r)
  | .modA a b, r =>
      match evalVe b r with
      | some (.int 0) => evalVe a r
      | some (.int j) => num2 (evalVe a r) (some (.int j)) (· % ·)
      | _ => none

/-! ## Predicates (three-valued) -/

/-- A predicate evaluates to `Option Bool` (SQL three-valued logic). -/
inductive Pred where
  /-- `a = b` (type-strict equality). -/
  | eq : VExpr → VExpr → Pred
  /-- `a < b` (integer comparison). -/
  | lt : VExpr → VExpr → Pred
  /-- `a <= b` (integer comparison). -/
  | le : VExpr → VExpr → Pred
  /-- `a > b` (integer comparison). -/
  | gt : VExpr → VExpr → Pred
  /-- `a >= b` (integer comparison). -/
  | ge : VExpr → VExpr → Pred
  /-- `p AND q`. -/
  | and : Pred → Pred → Pred
  /-- `p OR q`. -/
  | or : Pred → Pred → Pred
  /-- `NOT p`. -/
  | not : Pred → Pred
  /-- `a IS NULL`. -/
  | isNull : VExpr → Pred
  /-- `e BETWEEN lo AND hi` (numeric). -/
  | between : VExpr → VExpr → VExpr → Pred
  /-- Evaluate `p` on the first `n` cells of the row. Proof-device used by
    the filter-join commutation lemma; the emitter never emits it. -/
  | onPrefix : Nat → Pred → Pred

/-- Evaluate a predicate against a row (three-valued). -/
def evalPred : Pred → Row → Option Bool
  | .eq a b, r => eq3 (evalVe a r) (evalVe b r)
  | .lt a b, r => cmp3 (· < ·) (evalVe a r) (evalVe b r)
  | .le a b, r => cmp3 (· ≤ ·) (evalVe a r) (evalVe b r)
  | .gt a b, r => cmp3 (· > ·) (evalVe a r) (evalVe b r)
  | .ge a b, r => cmp3 (· ≥ ·) (evalVe a r) (evalVe b r)
  | .and p q, r => and3 (evalPred p r) (evalPred q r)
  | .or p q, r => or3 (evalPred p r) (evalPred q r)
  | .not p, r => not3 (evalPred p r)
  | .isNull a, r => isNullOf (evalVe a r)
  | .between e lo hi, r =>
      and3 (cmp3 (· ≥ ·) (evalVe e r) (evalVe lo r)) (cmp3 (· ≤ ·) (evalVe e r) (evalVe hi r))
  | .onPrefix n p, r => evalPred p (r.take n)

/-! ## Relational operators -/

/-- `WHERE p` — keep rows whose predicate evaluates to `some true`. -/
def Filter (p : Pred) (R : TypedRelation) : TypedRelation :=
  ⟨R.cols, R.rows.filter (fun r => evalPred p r = some true)⟩

/-- `SELECT <expr list>` — projection: evaluate the target expressions on
  every row (image), which also realizes DISTINCT for free under set
  semantics. -/
def Project (targets : List VExpr) (R : TypedRelation) : TypedRelation :=
  ⟨targets.length, R.rows.image (fun r => targets.map (fun e => evalVe e r))⟩

/-- `SELECT *` under a fixed schema column order: the identity projection. -/
def ProjectStar (R : TypedRelation) : TypedRelation := R

/-- `a JOIN b ON c`. Rows are the concatenation of the left and right rows;
    the condition is evaluated on the concatenated row. -/
def Join (c : Pred) (a b : TypedRelation) : TypedRelation :=
  ⟨a.cols + b.cols,
    ((a.rows ×ˢ b.rows).image (fun p => p.1 ++ p.2)).filter
      (fun r => evalPred c r = some true)⟩

/-- `a UNION b` (also used for `UNION ALL`: under set semantics both are set
  union; the bag-multiplicity difference is out of scope). Precondition:
  `a.cols = b.cols` — the ROW SETS are unioned without a width check, so the
  emitter must refuse width-mismatched UNION pairs at lowering time (it
  infers each branch's column count and refuses on mismatch; the model
  itself leaves row-width conformance to the `TableOK` premise). -/
def Union (a b : TypedRelation) : TypedRelation :=
  ⟨a.cols, a.rows ∪ b.rows⟩

/-! ## Semi- / anti-join operators (P1: IN / NOT IN rewrites) -/

/-- `x IN (SELECT y FROM t)` as a row filter over `a`: keep rows whose key
  cell is non-null and equals some (non-null) key of `b`. A NULL outer key
  makes the IN predicate unknown, so the row is dropped (3VL discipline). -/
def FilterIn (ka kb : Nat) (a b : TypedRelation) : TypedRelation :=
  ⟨a.cols, a.rows.filter (fun ar =>
    decide ((ar.getD ka none).isSome = true ∧ ∃ br ∈ b.rows, br.getD kb none = ar.getD ka none))⟩

/-- `x NOT IN (SELECT y FROM t)` as a row filter over `a`, with SQL 3VL
  semantics: if `b` contains a NULL key, *every* row's NOT IN is unknown and
  the result is empty; otherwise rows with a NULL outer key are dropped and
  remaining rows must differ from every key of `b`. -/
def FilterNotIn (ka kb : Nat) (a b : TypedRelation) : TypedRelation :=
  ⟨a.cols,
    if _h : ∃ br ∈ b.rows, br.getD kb none = none then ∅
    else a.rows.filter (fun ar =>
      decide ((ar.getD ka none).isSome = true ∧ ∀ br ∈ b.rows, br.getD kb none ≠ ar.getD ka none))⟩

/-- Pure anti-join: keep rows of `a` whose key matches no row of `b`
  (no NULL reasoning of its own — `NOT IN` rewrites reach it only through
  the explicit NOT NULL premises of `filternotin_leftjoin_isnull`). -/
def AntiJoin (ka kb : Nat) (a b : TypedRelation) : TypedRelation :=
  ⟨a.cols, a.rows.filter (fun ar =>
    decide (∀ br ∈ b.rows, ar.getD ka none ≠ br.getD kb none))⟩

/-- `a LEFT JOIN b ON c`: matched concatenations unioned with the
  null-extended rows of every unmatched `a` row (right columns all NULL). -/
def LeftJoin (c : Pred) (a b : TypedRelation) : TypedRelation :=
  ⟨a.cols + b.cols,
    ((a.rows ×ˢ b.rows).filter (fun p => evalPred c (p.1 ++ p.2) = some true)).image
        (fun p => p.1 ++ p.2)
      ∪ (a.rows.filter (fun ar =>
          decide (∀ br ∈ b.rows, evalPred c (ar ++ br) ≠ some true))).image
        (fun ar => ar ++ List.replicate b.cols none)⟩

end Sqlsem
