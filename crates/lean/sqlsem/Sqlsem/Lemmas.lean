/-
Copyright (c) 2026 GaussDB Heptadecagon contributors. Released under MIT OR Apache-2.0.

Sqlsem.Lemmas — the base lemma library.

Three groups, matching the thin-slice plan (research report §10 step 1):

1. **Three-valued logic laws** (`and3_comm`, `or3_comm`, `not3_involutive`).
2. **Rewrite-shape lemmas** used by generated proofs:
   `between_eq_eval` (the whole semantic content of `between-to-eq`),
   `row_map_getD_range` / `pointwise_cols_id_range` / `project_cols_id`
   (the identity-projection content of `eliminate-select-star`),
   `filter_congr_eq` and `cell_int_col` (plumbing for emitted proofs).
3. **filter-join commutation** (`join_filter_left`): filtering the left input
   of a join equals filtering the joined result on the left-prefix predicate.
-/

import Sqlsem.Basic

/-!
The semantic core (`Sqlsem.Basic`) is dependency-free (pure Lean core);
only the lemma layer pulls Mathlib (`Finset.filter_congr`, `mem_filter`,
`mem_image`, `mem_product`, tactics). The image helpers are proved locally so
they survive Mathlib API moves; narrowing the `import Mathlib` to the needed
modules is a deliberate P1 optimization; the pinned cache makes the full
import cheap.
-/

namespace Sqlsem

/-! ## Three-valued logic laws -/

theorem and3_comm (a b : Option Bool) : and3 a b = and3 b a := by
  match a, b with
  | none, none => rfl
  | none, some c => cases c <;> rfl
  | some c, none => cases c <;> rfl
  | some c, some d => cases c <;> cases d <;> rfl

theorem or3_comm (a b : Option Bool) : or3 a b = or3 b a := by
  match a, b with
  | none, none => rfl
  | none, some c => cases c <;> rfl
  | some c, none => cases c <;> rfl
  | some c, some d => cases c <;> cases d <;> rfl

theorem not3_involutive (a : Option Bool) : not3 (not3 a) = a := by
  cases a <;> simp [not3]

/-! ## Row projection: expanding `SELECT *` to the full column list -/

/-- Helper: mapping the shifted `getD` over the index range of `a :: l`
  yields `a` followed by the index range of `l`. -/
theorem map_getD_cons_range : ∀ (m : Nat) (a : Option Dom) (l : Row),
    (List.range (m + 1)).map (fun i => (a :: l).getD i none)
      = a :: (List.range m).map (fun i => l.getD i none) := by
  intro m a l
  induction m with
  | zero => simp [List.range_succ]
  | succ m ih =>
      have h1 : List.range (m + 1 + 1) = List.range (m + 1) ++ [m + 1] := List.range_succ
      rw [h1, List.map_append, ih]
      rw [List.range_succ, List.map_append]
      simp

/-- Mapping `getD … none` over the index range of a row reproduces the row. -/
theorem row_map_getD_range : ∀ (r : Row) (n : Nat), r.length = n →
    (List.range n).map (fun i => r.getD i none) = r := by
  intro r
  induction r with
  | nil =>
      intro n h
      simp only [List.length_nil] at h
      subst h
      simp
  | cons a l ih =>
      intro n h
      have hn : n = l.length + 1 := by
        simp only [List.length_cons] at h
        omega
      subst hn
      rw [map_getD_cons_range, ih l.length rfl]

/-- Full-schema-order projection of a row is the row itself. -/
theorem pointwise_cols_id_range (n : Nat) (r : Row) (hl : r.length = n) :
    (List.map VExpr.col (List.range n)).map (fun e => evalVe e r) = r := by
  rw [List.map_map]
  show List.map (fun i => evalVe (VExpr.col i) r) (List.range n) = r
  simp only [evalVe]
  exact row_map_getD_range r n hl

/-! ## Self-contained Finset image helpers -/

/-- If a function is the identity on every element of a finset, the image is
  the finset itself (pointwise form; kept local so the lemma layer does not
  depend on where Mathlib happens to have moved this fact). -/
theorem image_self_of_pointwise {α : Type*} [DecidableEq α] {f : α → α}
    {s : Finset α} (h : ∀ x ∈ s, f x = x) : s.image f = s := by
  ext y
  simp only [Finset.mem_image]
  constructor
  · rintro ⟨x, hx, rfl⟩
    rw [h x hx]
    exact hx
  · exact fun hy => ⟨y, hy, by rw [h y hy]⟩

/-- Pointwise-equal functions have equal images (pointwise form). -/
theorem image_congr_pointwise {α β : Type*} [DecidableEq β] {f g : α → β}
    {s : Finset α} (h : ∀ x ∈ s, f x = g x) : s.image f = s.image g := by
  ext y
  simp only [Finset.mem_image]
  constructor
  · rintro ⟨x, hx, rfl⟩
    exact ⟨x, hx, (h x hx).symm⟩
  · rintro ⟨x, hx, rfl⟩
    exact ⟨x, hx, h x hx⟩

/-- Expanding `SELECT *` into the full schema-order column list is the
  identity projection (the semantic content of `eliminate-select-star`). -/
theorem project_cols_id (ts : List VExpr) (R : TypedRelation)
    (hlen : ts.length = R.cols)
    (h : ∀ r ∈ R.rows, ts.map (fun e => evalVe e r) = r) :
    Project ts R = R := by
  have himg : R.rows.image (fun r => ts.map (fun e => evalVe e r)) = R.rows :=
    image_self_of_pointwise h
  unfold Project
  rw [himg, hlen]

/-! ## Filter plumbing -/

/-- Two predicates that agree on every row of the relation give the same
  filter. -/
theorem filter_congr_eq (p q : Pred) (R : TypedRelation)
    (h : ∀ r ∈ R.rows, evalPred p r = evalPred q r) :
    Filter p R = Filter q R := by
  simp only [Filter]
  rw [Finset.filter_congr (fun r hr => by rw [h r hr])]

/-- Bridge: a schema-level "column is integer" premise gives the expression
  premise used by `between_eq_eval`. -/
theorem cell_int_col {R : TypedRelation} {idx : Nat}
    (h : ∀ r ∈ R.rows, CellInt (r.getD idx none)) (r : Row) (hr : r ∈ R.rows) :
    CellInt (evalVe (VExpr.col idx) r) := by
  simp only [evalVe]
  exact h r hr

/-! ## `between-to-eq` — degenerate BETWEEN equals equality (3VL) -/

/-- `e BETWEEN v AND v` evaluates exactly like `e = v` (three-valued), given
  that `e`'s value is a non-null integer on this row. The integer premise is
  extracted from the schema by the emitter (INTEGER column) — this is the
  "premise made explicit" pattern of the research report §4. -/
theorem between_eq_eval (e v : VExpr) (r : Row) (he : CellInt (evalVe e r)) :
    evalPred (Pred.between e v v) r = evalPred (Pred.eq e v) r := by
  simp only [evalPred, evalVe]
  cases hx : evalVe e r with
  | none => rw [hx] at he; simp [CellInt] at he
  | some d =>
      cases d with
      | int i =>
          rw [hx] at he
          simp only [CellInt] at he
          cases hv : evalVe v r with
          | none => simp [cmp3, eq3, and3]
          | some d2 =>
              cases d2 with
              | int j =>
                  have hs : ∀ p q : Bool, and3 (some p) (some q) = some (p && q) := by
                    intro p q; cases p <;> cases q <;> rfl
                  simp only [cmp3, eq3, hs]
                  congr 1
                  by_cases h : i = j
                  · subst h; simp
                  · cases hb : decide (i ≥ j) <;> cases hl : decide (i ≤ j) <;>
                      simp [h, hb, hl]
                    all_goals
                      try exact absurd (Int.le_antisymm (decide_eq_true_iff.mp hl)
                        (decide_eq_true_iff.mp hb)) h
              | str _ => simp [cmp3, eq3, and3]
              | bool _ => simp [cmp3, eq3, and3]
      | str _ => rw [hx] at he; simp [CellInt] at he
      | bool _ => rw [hx] at he; simp [CellInt] at he

/-! ## `nvl-to-case` — NVL(a, t) equals CASE WHEN a IS NULL THEN t ELSE a -/

/-- Expression-level content of `nvl-to-case`: evaluating `NVL(a, t)` gives
  the same cell as evaluating `CASE WHEN a IS NULL THEN t ELSE a END`, for
  every row. The proof is a case split on `a`'s value routed through the
  shared NULL test (`isNullOf`) — genuine 3VL content, not definitional. -/
theorem eval_nvl_case (a t : VExpr) (r : Row) :
    evalVe (VExpr.nvl a t) r = evalVe (VExpr.caseWhen a t a) r := by
  simp only [evalVe, isNullOf]
  cases h : evalVe a r <;> simp [h, isNullOf]

/-- Pointwise congruence of projections: if the two target lists evaluate
  equally on every row, the projections are equal. -/
theorem project_congr (xs ys : List VExpr) (R : TypedRelation)
    (hlen : xs.length = ys.length)
    (h : ∀ r ∈ R.rows, xs.map (fun e => evalVe e r) = ys.map (fun e => evalVe e r)) :
    Project xs R = Project ys R := by
  have himg : R.rows.image (fun r => xs.map (fun e => evalVe e r))
      = R.rows.image (fun r => ys.map (fun e => evalVe e r)) :=
    image_congr_pointwise h
  unfold Project
  rw [hlen, himg]

/-! ## Relation-level rewrite wrappers used by emitted proofs -/

/-- The `between-to-eq` rewrite at relation level: replacing a degenerate
  `BETWEEN v AND v` filter by an equality filter preserves the relation,
  given the schema integer premise on the subject column. -/
theorem filter_between_eq (e v : VExpr) (R : TypedRelation)
    (h : ∀ r ∈ R.rows, CellInt (evalVe e r)) :
    Filter (Pred.between e v v) R = Filter (Pred.eq e v) R := by
  apply filter_congr_eq
  intro r hr
  exact between_eq_eval e v r (h r hr)

/-- Congruence of `AND` predicates under pointwise agreement (used when a
  rewrite happens inside a conjunct). -/
theorem evalPred_and_congr (p p' q q' : Pred) (r : Row)
    (hp : evalPred p r = evalPred p' r) (hq : evalPred q r = evalPred q' r) :
    evalPred (Pred.and p q) r = evalPred (Pred.and p' q') r := by
  simp only [evalPred]
  rw [hp, hq]

/-! ## P1: three-valued OR, set-level OR→UNION, projection over union -/

/-- 3VL: `or3` yields `some true` exactly when one side is `some true`. -/
theorem or3_some_true (a b : Option Bool) :
    or3 a b = some true ↔ a = some true ∨ b = some true := by
  match a, b with
  | none, none => simp [or3]
  | none, some c => cases c <;> simp [or3]
  | some c, none => cases c <;> simp [or3]
  | some c, some d => cases c <;> cases d <;> simp [or3]

/-- `WHERE c1 OR c2` equals the union of the two filtered branches — the
  set-semantics content of `or-to-union-all`. -/
theorem filter_or_union (p q : Pred) (R : TypedRelation) :
    Filter (Pred.or p q) R = Union (Filter p R) (Filter q R) := by
  simp only [Filter, Union, TypedRelation.mk.injEq]
  refine ⟨trivial, ?_⟩
  ext r
  simp only [Filter, Union, evalPred, Finset.mem_filter, Finset.mem_union,
    decide_eq_true_iff, or3_some_true, iff_self_and]
  constructor
  · intro h
    exact match h.2 with
      | Or.inl hp => Or.inl ⟨h.1, hp⟩
      | Or.inr hq => Or.inr ⟨h.1, hq⟩
  · intro h
    exact match h with
      | Or.inl hh => ⟨hh.1, Or.inl hh.2⟩
      | Or.inr hh => ⟨hh.1, Or.inr hh.2⟩

/-- Projection distributes over set union (used by `or-to-union-all`). -/
theorem project_union (ts : List VExpr) (a b : TypedRelation) :
    Project ts (Union a b) = Union (Project ts a) (Project ts b) := by
  simp only [Project, Union, TypedRelation.mk.injEq, Finset.image_union]

/-! ## P1: projection of a concatenated row keeps the left row -/

/-- Projecting a concatenated row `ar ++ br` on the index range of `ar`
  reproduces `ar` (used by the IN / NOT IN join theorems). -/
theorem map_getD_range_append_left : ∀ (ar : Row) (br : Row),
    (List.range ar.length).map (fun i => (ar ++ br).getD i none) = ar := by
  intro ar
  induction ar with
  | nil => intro br; simp
  | cons a as ih =>
      intro br
      show List.map (fun i => (a :: (as ++ br)).getD i none) (List.range (as.length + 1))
          = a :: as
      rw [map_getD_cons_range, ih br]

/-- `eq3` yields `some true` exactly for equal, non-null cells. -/
theorem eq3_some_true {x z : Option Dom} (h : eq3 x z = some true) :
    x.isSome = true ∧ z.isSome = true ∧ x = z := by
  cases x with
  | none => simp [eq3] at h
  | some d =>
      cases d with
      | int i =>
          cases z with
          | none => simp [eq3] at h
          | some d2 =>
              cases d2 with
              | int j => simp [eq3] at h; subst h; simp
              | str _ => simp [eq3] at h
              | bool _ => simp [eq3] at h
      | str s =>
          cases z with
          | none => simp [eq3] at h
          | some d2 =>
              cases d2 with
              | int _ => simp [eq3] at h
              | str t => simp [eq3] at h; subst h; simp
              | bool _ => simp [eq3] at h
      | bool b =>
          cases z with
          | none => simp [eq3] at h
          | some d2 =>
              cases d2 with
              | int _ => simp [eq3] at h
              | str _ => simp [eq3] at h
              | bool c => simp [eq3] at h; subst h; simp

/-- Projection of a concatenated row on the left row's full column range is
  the left row. -/
theorem proj_concat_left (la : Nat) (ar br : Row) (h : ar.length = la) :
    (List.map VExpr.col (List.range la)).map (fun e => evalVe e (ar ++ br)) = ar := by
  rw [List.map_map]
  show List.map (fun i => evalVe (VExpr.col i) (ar ++ br)) (List.range la) = ar
  simp only [evalVe]
  have hla : la = ar.length := h.symm
  rw [hla]
  exact map_getD_range_append_left ar br

/-! ## P1: IN → INNER JOIN (set semantics) -/

/-- The equality-join condition on a concatenated row reduces to the 3VL
  equality of the two key cells (needs both length premises for the
  append-index arithmetic). -/
theorem join_eq_key_eval (ka kb la lb : Nat) (ar br : Row)
    (hka : ka < la) (hkb : kb < lb)
    (h1 : ar.length = la) (h2 : br.length = lb) :
    evalPred (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) (ar ++ br)
      = eq3 (ar.getD ka none) (br.getD kb none) := by
  simp only [evalPred, evalVe]
  have ha1 : (ar ++ br).getD ka none = ar.getD ka none :=
    List.getD_append ar br none ka (by omega)
  have ha2 : (ar ++ br).getD (la + kb) none = br.getD kb none := by
    rw [List.getD_append_right ar br none (la + kb) (by omega)]
    have h : la + kb - List.length ar = kb := by omega
    rw [h]
  rw [ha1, ha2]

/-- `WHERE x IN (subquery)` lowered as `FilterIn` equals the projected INNER
  JOIN the rule rewrites to, under set semantics. The projection must cover
  exactly the outer table's columns (the emitter checks this); no uniqueness
  premise is needed because set semantics collapses duplicate join outputs —
  the PK premise the corpus talks about is a bag-semantics premise. -/
theorem join_project_filterin (ka kb la lb : Nat) (a b : TypedRelation)
    (hka : ka < la) (hkb : kb < lb)
    (hac : a.cols = la) (hbc : b.cols = lb)
    (ha : ∀ r ∈ a.rows, r.length = la)
    (hb : ∀ r ∈ b.rows, r.length = lb) :
    Project (List.map VExpr.col (List.range la))
        (Join (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) a b)
      = FilterIn ka kb a b := by
  have hproj : ∀ (ar br : Row), ar.length = la →
      (List.map VExpr.col (List.range la)).map (fun e => evalVe e (ar ++ br)) = ar :=
    fun ar br hlen => proj_concat_left la ar br hlen
  unfold Project Join FilterIn
  simp only [TypedRelation.mk.injEq]
  refine ⟨?_, ?_⟩
  · simp [List.length_range, hac]
  · ext y
    constructor
    · intro hmem
      obtain ⟨j, hj_mem, hy⟩ := Finset.mem_image.mp hmem
      obtain ⟨hj_img, hc⟩ := Finset.mem_filter.mp hj_mem
      obtain ⟨⟨ar, br⟩, hprod, hconcat⟩ := Finset.mem_image.mp hj_img
      obtain ⟨har, hbr⟩ := Finset.mem_product.mp hprod
      have harlen : ar.length = la := ha ar har
      have hbrlen : br.length = lb := hb br hbr
      have hj_eq : ar ++ br = j := hconcat
      have hy_ar : y = ar := by
        rw [← hy, ← hj_eq]
        exact hproj ar br harlen
      rw [hy_ar]
      have hcond' : eq3 (ar.getD ka none) (br.getD kb none) = some true := by
        have hc2 := hc
        rw [← hj_eq] at hc2
        rw [join_eq_key_eval ka kb la lb ar br hka hkb harlen hbrlen] at hc2
        exact hc2
      obtain ⟨his1, _his2, heq⟩ := eq3_some_true hcond'
      refine Finset.mem_filter.mpr ⟨har, ?_⟩
      show decide ((ar.getD ka none).isSome = true
            ∧ ∃ br' ∈ b.rows, br'.getD kb none = ar.getD ka none) = true
      rw [decide_eq_true_iff]
      exact ⟨his1, ⟨br, hbr, heq.symm⟩⟩
    · intro hmem
      obtain ⟨hy_a, hcond⟩ := Finset.mem_filter.mp hmem
      obtain ⟨his, ⟨br, hbr, heq⟩⟩ := decide_eq_true_iff.mp hcond
      have hylen : y.length = la := ha y hy_a
      have hc : evalPred (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) (y ++ br)
          = some true := by
        obtain ⟨v, hv⟩ := Option.isSome_iff_exists.mp his
        rw [join_eq_key_eval ka kb la lb y br hka hkb hylen (hb br hbr), heq, hv]
        cases v <;> simp [eq3]
      refine Finset.mem_image.mpr ⟨y ++ br, Finset.mem_filter.mpr
        ⟨Finset.mem_image.mpr ⟨(y, br),
          Finset.mem_product.mpr ⟨hy_a, hbr⟩, rfl⟩, hc⟩, ?_⟩
      exact hproj y br hylen

/-! ## P1: NOT IN → LEFT JOIN + IS NULL (both NOT NULL premises explicit) -/

/-- `WHERE x NOT IN (subquery)` lowered as `FilterNotIn` equals the rule's
  `LEFT JOIN + IS NULL` rewrite, **given both NOT NULL premises**: every key
  of `b` and every outer key of `a` must be non-null. Without them the
  rewrite is genuinely wrong (a NULL in `b` makes NOT IN unknown for every
  row; a NULL outer key is kept by LEFT JOIN+IS NULL but dropped by NOT IN) —
  the classic trap, made explicit as theorem premises. -/
theorem filternotin_leftjoin_isnull (ka kb la lb : Nat) (a b : TypedRelation)
    (hka : ka < la) (hkb : kb < lb)
    (hac : a.cols = la) (hbc : b.cols = lb)
    (ha : ∀ r ∈ a.rows, r.length = la)
    (hb : ∀ r ∈ b.rows, r.length = lb)
    (hnullb : ∀ br ∈ b.rows, br.getD kb none ≠ none)
    (hnulla : ∀ ar ∈ a.rows, ar.getD ka none ≠ none) :
    Project (List.map VExpr.col (List.range la))
        (Filter (Pred.isNull (VExpr.col (la + kb)))
          (LeftJoin (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) a b))
      = FilterNotIn ka kb a b := by
  have hisnull_rep : ∀ (ar : Row), ar.length = la →
      evalPred (Pred.isNull (VExpr.col (la + kb))) (ar ++ List.replicate lb none)
        = some true := by
    intro ar hlen
    simp only [evalPred, evalVe]
    have h1 : (ar ++ List.replicate lb none).getD (la + kb) none = none := by
      rw [List.getD_append_right ar (List.replicate lb none) none (la + kb) (by omega)]
      have h2 : la + kb - List.length ar = kb := by omega
      rw [h2]
      simp
    rw [h1]
    simp [isNullOf]
  unfold Filter LeftJoin FilterNotIn Project
  simp only [TypedRelation.mk.injEq]
  refine ⟨by simp [List.length_range, hac], ?_⟩
  have hno : ¬ ∃ br ∈ b.rows, br.getD kb none = none := by
    rintro ⟨br, hbr, hb0⟩
    exact hnullb br hbr hb0
  rw [dif_neg hno, Finset.filter_union]
  -- the matched half of the LEFT JOIN dies under the IS-NULL filter
  have hmatched_empty :
      (((a.rows ×ˢ b.rows).filter
          (fun p => evalPred (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) (p.1 ++ p.2)
            = some true)).image (fun p => p.1 ++ p.2)).filter
        (fun r => evalPred (Pred.isNull (VExpr.col (la + kb))) r = some true) = ∅ := by
    refine Finset.eq_empty_iff_forall_notMem.mpr ?_
    intro y hy
    obtain ⟨hy_mem, hy_null⟩ := Finset.mem_filter.mp hy
    obtain ⟨y2, hy2_mem, hy2_y⟩ := Finset.mem_image.mp hy_mem
    obtain ⟨hy2_prod, hy2_null⟩ := Finset.mem_filter.mp hy2_mem
    obtain ⟨ar, br⟩ := y2
    have hconcat : ar ++ br = y := hy2_y
    obtain ⟨har, hbr⟩ := Finset.mem_product.mp hy2_prod
    have harlen : ar.length = la := ha ar har
    have hbrlen : br.length = lb := hb br hbr
    have hnb : br.getD kb none ≠ none := hnullb br hbr
    have hc2 : evalPred (Pred.isNull (VExpr.col (la + kb))) (ar ++ br) = some false := by
      simp only [evalPred, evalVe]
      have h1 : (ar ++ br).getD (la + kb) none = br.getD kb none := by
        rw [List.getD_append_right ar br none (la + kb) (by omega)]
        have h2 : la + kb - List.length ar = kb := by omega
        rw [h2]
      rw [h1]
      cases hbk : br.getD kb none with
      | none => exact absurd hbk hnb
      | some v => simp [isNullOf]
    rw [← hconcat] at hy_null
    rw [hc2] at hy_null
    simp at hy_null
  rw [hmatched_empty, Finset.empty_union]
  ext y
  constructor
  · intro hmem
    obtain ⟨x, hx_mem, hx_y⟩ := Finset.mem_image.mp hmem
    obtain ⟨hx_unmatched, _hx_null⟩ := Finset.mem_filter.mp hx_mem
    obtain ⟨ar, har_mem, hconcat⟩ := Finset.mem_image.mp hx_unmatched
    obtain ⟨hy_a, hcne⟩ := Finset.mem_filter.mp har_mem
    have hxc : x = ar ++ List.replicate lb none := by
      rw [hbc] at hconcat
      exact hconcat.symm
    have hy_ar : y = ar := by
      rw [← hx_y, hxc]
      exact proj_concat_left la ar (List.replicate lb none) (ha ar hy_a)
    rw [hy_ar]
    refine Finset.mem_filter.mpr ⟨hy_a, ?_⟩
    show decide ((ar.getD ka none).isSome = true
          ∧ ∀ br ∈ b.rows, br.getD kb none ≠ ar.getD ka none) = true
    rw [decide_eq_true_iff]
    have his : (ar.getD ka none).isSome = true := by
      cases h : ar.getD ka none with
      | none => exact absurd h (hnulla ar hy_a)
      | some v => simp
    refine ⟨his, ?_⟩
    have hcne' : ∀ br ∈ b.rows,
        evalPred (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) (ar ++ br) ≠ some true :=
      decide_eq_true_iff.mp hcne
    intro br hbr hbeq
    have hct : evalPred (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) (ar ++ br)
        = some true := by
      rw [join_eq_key_eval ka kb la lb ar br hka hkb (ha ar hy_a) (hb br hbr), hbeq]
      obtain ⟨v, hv⟩ := Option.isSome_iff_exists.mp his
      rw [hv]
      cases v <;> simp [eq3]
    exact hcne' br hbr hct
  · intro hmem
    obtain ⟨hy_a, hcond⟩ := Finset.mem_filter.mp hmem
    obtain ⟨his, hne⟩ := decide_eq_true_iff.mp hcond
    have hunmem : y ++ List.replicate lb none ∈
        (Finset.image (fun ar => ar ++ List.replicate b.cols none)
          (a.rows.filter (fun ar => decide (∀ br ∈ b.rows,
            evalPred (Pred.eq (VExpr.col ka) (VExpr.col (la + kb))) (ar ++ br) ≠ some true)))) := by
      refine Finset.mem_image.mpr ⟨y, Finset.mem_filter.mpr ⟨hy_a, ?_⟩, ?_⟩
      · rw [decide_eq_true_iff]
        intro br hbr hct
        rw [join_eq_key_eval ka kb la lb y br hka hkb (ha y hy_a) (hb br hbr)] at hct
        obtain ⟨_s1, _s2, e12⟩ := eq3_some_true hct
        exact hne br hbr e12.symm
      · rw [hbc]
    refine Finset.mem_image.mpr
      ⟨y ++ List.replicate lb none,
        Finset.mem_filter.mpr
          ⟨Finset.mem_image.mpr ⟨y, Finset.mem_filter.mpr ⟨hy_a, ?_⟩, by rw [hbc]⟩,
            hisnull_rep y (ha y hy_a)⟩,
        ?_⟩
    · rw [decide_eq_true_iff]
      intro br hbr hct
      rw [join_eq_key_eval ka kb la lb y br hka hkb (ha y hy_a) (hb br hbr)] at hct
      obtain ⟨_s1, _s2, e12⟩ := eq3_some_true hct
      exact hne br hbr e12.symm
    · exact proj_concat_left la y (List.replicate lb none) (ha y hy_a)

/-! ## P1: expression-level rewrites (DECODE, ‖→concat, MOD(n,0)) -/

/-- A-mode `‖` and DuckDB `concat` coincide (NULL treated as the empty string
  on both sides). The DuckDB side is the *documented axiom* established by
  spinduck's probes — modeled here as a definition, not derived. -/
theorem concatA_concatDd_eval (a b : VExpr) (r : Row) :
    evalVe (VExpr.concatA a b) r = evalVe (VExpr.concatDd a b) r := by
  simp [evalVe]

/-- The `MOD(n, 0) → n` guard: A-mode MOD with a literal zero divisor
  evaluates to the dividend itself (NULL propagates). Nonzero divisors are
  out of the proven scope (Int.emod truncation caveat, see `modA`). -/
theorem modA_zero_eval (n : VExpr) (r : Row) :
    evalVe (VExpr.modA n (VExpr.lit (Dom.int 0))) r = evalVe n r := by
  simp only [evalVe]


/-! ## Filter–join commutation -/

/-- Taking the prefix of an append at the left list's length gives the left
  list (proved locally; the general `take_append` lemmas have moved between
  Mathlib versions). -/
theorem take_append_self {α : Type*} (l₁ l₂ : List α) :
    (l₁ ++ l₂).take l₁.length = l₁ := by
  induction l₁ with
  | nil => simp
  | cons a t ih =>
      have hpos : 0 < t.length + 1 := by omega
      show List.take (t.length + 1) (a :: (t ++ l₂)) = a :: t
      rw [List.take_cons hpos]
      have hsub : t.length + 1 - 1 = t.length := by omega
      rw [hsub, ih]

/-- Filtering the left input of a join is the same as filtering the joined
  result with the left-restricted predicate (`Pred.onPrefix`). Requires the
  left relation to be schema-conformant (rows have exactly its column count)
  so that "left prefix" is well-defined on concatenated rows. -/
theorem join_filter_left (c p : Pred) (a b : TypedRelation) (n : Nat)
    (hac : a.cols = n) (ha : ∀ r ∈ a.rows, r.length = n) :
    Join c (Filter p a) b = Filter (Pred.onPrefix n p) (Join c a b) := by
  have row_eq : ∀ x : Row,
      x ∈ (Join c (Filter p a) b).rows ↔ x ∈ (Filter (Pred.onPrefix n p) (Join c a b)).rows := by
    intro x
    constructor
    · intro hx
      have hc : evalPred c x = some true := (Finset.mem_filter.mp hx).2
      obtain ⟨⟨ar, br⟩, hmem, hconcat⟩ :=
        Finset.mem_image.mp (Finset.mem_filter.mp hx).1
      obtain ⟨hpf, hbr⟩ := Finset.mem_product.mp hmem
      have har : ar ∈ a.rows := (Finset.mem_filter.mp hpf).1
      have hcon : ar ++ br = x := hconcat
      have hnar : n = ar.length := by
        have := ha ar har
        omega
      refine Finset.mem_filter.mpr
        ⟨Finset.mem_filter.mpr
          ⟨Finset.mem_image.mpr ⟨(ar, br),
            Finset.mem_product.mpr ⟨har, hbr⟩,
            hconcat⟩, hc⟩, ?_⟩
      rw [← hcon, hnar]
      show evalPred p (List.take (List.length ar) (ar ++ br)) = some true
      rw [take_append_self ar br]
      exact (Finset.mem_filter.mp hpf).2
    · intro hx
      have hp : evalPred p (List.take n x) = some true := (Finset.mem_filter.mp hx).2
      have hc : evalPred c x = some true :=
        (Finset.mem_filter.mp (Finset.mem_filter.mp hx).1).2
      obtain ⟨⟨ar, br⟩, hmem, hconcat⟩ :=
        Finset.mem_image.mp (Finset.mem_filter.mp (Finset.mem_filter.mp hx).1).1
      obtain ⟨har, hbr⟩ := Finset.mem_product.mp hmem
      have hcon : ar ++ br = x := hconcat
      have hnar : n = ar.length := by
        have := ha ar har
        omega
      have hpa : evalPred p ar = some true := by
        rw [← hcon] at hp
        rw [hnar] at hp
        have hp2 : evalPred p (List.take (List.length ar) (ar ++ br)) = some true := hp
        rw [take_append_self ar br] at hp2
        exact hp2
      refine Finset.mem_filter.mpr
        ⟨Finset.mem_image.mpr ⟨(ar, br),
          Finset.mem_product.mpr ⟨Finset.mem_filter.mpr ⟨har, hpa⟩, hbr⟩, hconcat⟩, hc⟩
  simp only [Join, Filter, TypedRelation.mk.injEq]
  exact ⟨trivial, Finset.ext row_eq⟩

end Sqlsem
