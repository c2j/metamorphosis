//! Program assembly: IR pair + schema → a complete generated Lean module
//! (env structure, `qo` / `qr` definitions, theorem + proof script).
//!
//! Proof strategies are per-rule. A rewrite pair lowered successfully but
//! matching no strategy yields [`EmitOutcome::NoProofStrategy`] — the theorem
//! is *never* emitted with `sorry` or `axiom`, so a green `lake build` always
//! means a kernel-checked proof.

use ogsql_parser::ast::Statement;

use crate::error::LeanResult;
use crate::ir::{emit_targets, LDom, LExpr, LPred, LRel};
use crate::lower::{lower_statement, EnvBuilder};
use crate::schema::LeanSchema;

/// Result of attempting to emit a verification program.
#[derive(Debug, Clone)]
pub enum EmitOutcome {
    /// A complete, proof-bearing Lean module.
    Program(GeneratedProgram),
    /// Refused during lowering (outside the SPJ slice / unresolved name).
    Unsupported { reason: String },
    /// Lowered fine, but no proof strategy exists for this rule id.
    NoProofStrategy { reason: String },
}

/// A generated Lean module plus its derived artifact stem.
#[derive(Debug, Clone)]
pub struct GeneratedProgram {
    /// Suggested file stem (no extension), derived from a content hash.
    pub artifact_stem: String,
    /// The full Lean source text.
    pub source: String,
}

/// Emit the verification program for a rewrite pair.
///
/// `rule_id` selects the proof strategy (`nvl-to-case`, `between-to-eq`,
/// `eliminate-select-star`). `orig_sql` / `rew_sql` are for doc comments only.
pub fn emit_program(
    orig: &Statement,
    rew: &Statement,
    orig_sql: &str,
    rew_sql: &str,
    schema: &LeanSchema,
    rule_id: Option<&str>,
) -> EmitOutcome {
    let mut env = EnvBuilder::default();
    let rule = rule_id;
    let lowered = (|| -> LeanResult<(LRel, LRel)> {
        let l1 = lower_statement(orig, schema, &mut env, rule)?;
        let l2 = lower_statement(rew, schema, &mut env, rule)?;
        Ok((l1, l2))
    })();

    let (l1, l2) = match lowered {
        Ok(p) => p,
        Err(e) => {
            return EmitOutcome::Unsupported {
                reason: e.to_string(),
            }
        }
    };

    let Some(rule) = rule_id else {
        return EmitOutcome::NoProofStrategy {
            reason: "no --rule given; provable rules are listed in PROVABLE_RULES".to_string(),
        };
    };

    let proof: Result<ProofPlan, String> = match rule {
        "nvl-to-case" => strategy_nvl(&l1, &l2, &env),
        "between-to-eq" => strategy_between(&l1, &l2, &env, schema),
        "eliminate-select-star" => strategy_star(&l1, &l2, &env),
        "or-to-union-all" => strategy_or_union(&l1, &l2),
        "union-to-union-all" => strategy_union_all(&l1, &l2),
        "in-to-join" => strategy_in_join(&l1, &l2, &env),
        "not-in-to-anti-join" => strategy_notin_join(&l1, &l2, &env, schema),
        "concat-align" => strategy_concat(&l1, &l2),
        "mod-zero-guard" => strategy_mod_zero(&l1, &l2),
        "nvl-to-coalesce" => strategy_nvl_coalesce(&l1, &l2),
        "decode-to-case" => strategy_decode(&l1, &l2),
        other => Err(format!("no proof strategy registered for rule '{other}'")),
    };
    let mut plan = match proof {
        Ok(plan) => plan,
        Err(reason) => {
            return EmitOutcome::NoProofStrategy { reason };
        }
    };
    // Strategies that normalize the emitted shape (`in-to-join` /
    // `not-in-to-anti-join` swap the join-condition operands so the rewritten
    // side matches the lemma's `eq (col ka) (col (la + kb))` pattern) fill
    // `side1` themselves; the blanket emission must not overwrite it.
    if plan.side0.is_empty() {
        plan.side0 = l1.emit();
    }
    if plan.side1.is_empty() {
        plan.side1 = l2.emit();
    }

    let source = assemble(&env, orig_sql, rew_sql, rule, &plan);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hasher::write(&mut hasher, source.as_bytes());
    let hash = format!("{:016x}", std::hash::Hasher::finish(&hasher));
    EmitOutcome::Program(GeneratedProgram {
        artifact_stem: hash,
        source,
    })
}

/// A fully-applied proof plan: emitted relation terms, premises, tactic lines.
struct ProofPlan {
    theorem_name: String,
    /// Lean text of the original-side relation (`qo` body).
    side0: String,
    /// Lean text of the rewritten-side relation (`qr` body).
    side1: String,
    /// Lean `Prop` terms, one per premise (after `db`).
    premises: Vec<String>,
    /// Tactic script lines (unindented; assembly adds the 2-space indent).
    tactics: Vec<String>,
}

// ── Shared helpers ───────────────────────────────────────────────────────

/// Decompose an emitted relation into its top shape (targets, filter, base).
enum TopShape {
    Star {
        filter: Option<LPred>,
        base: Box<LRel>,
    },
    Exprs {
        targets: Vec<LExpr>,
        filter: Option<LPred>,
        base: Box<LRel>,
    },
}

fn decompose(rel: &LRel) -> Option<TopShape> {
    match rel {
        LRel::ProjectStar { input } => match input.as_ref() {
            LRel::Filter { pred, input } => Some(TopShape::Star {
                filter: Some(pred.clone()),
                base: input.clone(),
            }),
            _ => Some(TopShape::Star {
                filter: None,
                base: input.clone(),
            }),
        },
        LRel::Project { targets, input } => match input.as_ref() {
            LRel::Filter { pred, input } => Some(TopShape::Exprs {
                targets: targets.clone(),
                filter: Some(pred.clone()),
                base: input.clone(),
            }),
            _ => Some(TopShape::Exprs {
                targets: targets.clone(),
                filter: None,
                base: input.clone(),
            }),
        },
        _ => None,
    }
}

/// The base relation if it is a direct table reference.
fn base_table(base: &LRel) -> Option<&str> {
    match base {
        LRel::Table { field } => Some(field),
        _ => None,
    }
}

/// Emit `(Filter p X)` or `X` unchanged.
fn filter_emit(f: &Option<LPred>, input_emit: String) -> String {
    match f {
        Some(p) => format!("(Filter {} {input_emit})", p.emit()),
        None => input_emit,
    }
}

fn emit_list(ts: &[LExpr]) -> String {
    // Routed through `ir::emit_targets` so a tactic's list spelling always
    // matches the goal's `Project` rendering syntactically (compact form for
    // identity lists — see the doc there).
    emit_targets(ts)
}

// ── Strategy: nvl-to-case ────────────────────────────────────────────────

/// Targets pairwise equal, except pairs of `Nvl(a, b)` vs `CaseWhen(a, b)`.
fn strategy_nvl(l1: &LRel, l2: &LRel, env: &EnvBuilder) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    };
    if t1.len() != t2.len() || f1 != f2 || b1 != b2 {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }
    let mut differing = 0usize;
    for (a, b) in t1.iter().zip(t2.iter()) {
        if a == b {
            continue;
        }
        match (a, b) {
            // The NVL output shape: CASE WHEN x IS NULL THEN y ELSE x END.
            (LExpr::Nvl(x, y), LExpr::CaseWhen(x2, y2, f2)) if x == x2 && y == y2 && f2 == x2 => {
                differing += 1
            }
            _ => {
                return Err(
                    "nvl-to-case: target pair is not an NVL/CASE rewrite of the proven shape"
                        .to_string(),
                )
            }
        }
    }
    if differing == 0 {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }
    let premises = table_ok_premises(env);
    Ok(ProofPlan {
        theorem_name: "r_nvl_to_case_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises,
        tactics: vec![
            format!("intro db {}", intro_pattern_names(env)),
            "simp only [qo, qr]".to_string(),
            format!(
                "rw [project_congr {} {} {} rfl (fun r _ => by simp [List.map_cons, List.map_nil, List.range_succ, eval_nvl_case])]",
                emit_list(&t1),
                emit_list(&t2),
                filter_emit(&f1, b1.emit()),
            ),
        ],
    })
}

/// `TableOK` premise list for the whole env.
fn table_ok_premises(env: &EnvBuilder) -> Vec<String> {
    env.fields
        .iter()
        .map(|(f, _, c)| format!("TableOK db.{f} {c}"))
        .collect()
}

/// Intro pattern for the env-derived `TableOK` premises only.
fn intro_pattern_names(env: &EnvBuilder) -> String {
    let k = env.fields.len();
    match k {
        1 => "_hok".to_string(),
        _ => {
            let names: Vec<String> = (0..k).map(|i| format!("_{i}")).collect();
            format!("⟨{}⟩", names.join(", "))
        }
    }
}

// ── Strategy: between-to-eq ──────────────────────────────────────────────

/// `Filter (between col v v) T` vs `Filter (eq col v) T` with `T` a direct
/// base table and the subject column INTEGER-typed in the schema.
fn strategy_between(
    l1: &LRel,
    l2: &LRel,
    env: &EnvBuilder,
    schema: &LeanSchema,
) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    };
    if t1 != t2 || b1 != b2 {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }
    let (Some(LPred::Between(e, lo, hi)), Some(LPred::Eq(e2, v2))) = (f1.as_ref(), f2.as_ref())
    else {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    };
    if lo != hi || e != e2 || lo != v2 {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }
    let field = base_table(&b1).ok_or_else(|| "base is not a direct table".to_string())?;
    let LExpr::Col(idx) = e else {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    };
    // The CellInt premise quantifies over the table's own rows, so the
    // BETWEEN subject must be a column of a single (non-joined) table.
    let (_, table_key, cols) = env
        .fields
        .iter()
        .find(|(f, _, _)| f == field)
        .ok_or_else(|| "between subject table not in env".to_string())?;
    if *idx >= *cols {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }
    let table = schema
        .find_table(table_key)
        .ok_or_else(|| "between subject table missing from schema".to_string())?;
    if !table.is_int_column(*idx) {
        return Err(format!(
            "BETWEEN subject must be an INTEGER column: '{}' is {:?}",
            table_key, table.columns[*idx].data_type
        ));
    }
    let mut premises = table_ok_premises(env);
    premises.push(format!(
        "∀ r ∈ db.{field}.rows, CellInt (r.getD {idx} none)"
    ));
    Ok(ProofPlan {
        theorem_name: "r_between_to_eq_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises,
        tactics: vec![
            "intro db hp".to_string(),
            "obtain ⟨hok, hint⟩ := hp".to_string(),
            "simp only [qo, qr]".to_string(),
            format!(
                "rw [filter_between_eq {} {} db.{field} (fun r hr => cell_int_col hint r hr)]",
                e.emit(),
                lo.emit(),
            ),
        ],
    })
}

// ── Strategy: eliminate-select-star ──────────────────────────────────────

/// `ProjectStar T` vs `Project (full column list) T` — the identity projection.
fn strategy_star(l1: &LRel, l2: &LRel, env: &EnvBuilder) -> Result<ProofPlan, String> {
    let (
        TopShape::Star {
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    };
    if f1 != f2 || b1 != b2 {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }
    // Targets must be the full schema-order column list 0..n.
    let n = t2.len();
    for (i, t) in t2.iter().enumerate() {
        if t != &LExpr::Col(i) {
            return Err(
                "shape mismatch: pair does not match the proven form of this rule".to_string(),
            );
        }
    }
    let field = base_table(&b1).ok_or_else(|| "base is not a direct table".to_string())?;
    let n_cols = env
        .fields
        .iter()
        .find(|(f, _, _)| f == field)
        .map(|(_, _, c)| *c)
        .ok_or_else(|| "star table not in env".to_string())?;
    if n != n_cols {
        return Err("shape mismatch: pair does not match the proven form of this rule".to_string());
    }

    let ts_lean = format!("(List.map VExpr.col (List.range {n}))");
    let input_lean = filter_emit(&f1, b1.emit());
    // Hoist the projection-identity facts into explicit `have`s: no `by`
    // blocks inside `rw [...]` (the bracket parser would eat the `;`).
    let (hlen_have, hfun_haves) = if f1.is_some() {
        let input_col = format!("{input_lean}.cols");
        (
            format!(
                "have hlen' : (List.map VExpr.col (List.range {n})).length = {input_col} := by\n      simp [List.length_map, List.length_range, Filter, hcols]"
            ),
            vec![
                format!(
                    "have hfun : ∀ r ∈ {input_lean}.rows, (List.map VExpr.col (List.range {n})).map (fun e => evalVe e r) = r := by"
                ),
                "  intro r hr".to_string(),
                format!("  have hr' : r ∈ db.{field}.rows := (Finset.mem_filter.mp hr).1"),
                format!("  exact pointwise_cols_id_range {n} r (hlen r hr')"),
            ],
        )
    } else {
        (
            format!(
                "have hlen' : (List.map VExpr.col (List.range {n})).length = {input_lean}.cols := by\n      simp [List.length_map, List.length_range, hcols]"
            ),
            vec![
                format!(
                    "have hfun : ∀ r ∈ {input_lean}.rows, (List.map VExpr.col (List.range {n})).map (fun e => evalVe e r) = r := by"
                ),
                format!("  exact fun r hr => pointwise_cols_id_range {n} r (hlen r hr)"),
            ],
        )
    };
    let mut tactics = vec![
        "intro db hok".to_string(),
        "obtain ⟨hcols, hlen⟩ := hok".to_string(),
        "simp only [qo, qr, ProjectStar]".to_string(),
        hlen_have,
    ];
    tactics.extend(hfun_haves);
    tactics.push(format!(
        "rw [project_cols_id {ts_lean} {input_lean} hlen' hfun]"
    ));
    Ok(ProofPlan {
        theorem_name: "r_eliminate_select_star_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: env
            .fields
            .iter()
            .map(|(f, _, c)| format!("TableOK db.{f} {c}"))
            .collect(),
        tactics,
    })
}

/// Swap the operands of the top-level `Pred.eq` inside a Join/LeftJoin,
/// normalizing the condition so the outer table's key comes first.
/// This is semantics-preserving (`Pred.eq` is commutative). Descends through
/// the `Project` / `Filter` wrappers the rewrites emit around the join
/// (NOT-IN's rewrite side is `Project → Filter(isNull) → LeftJoin`).
fn swap_join_cond(rel: &LRel) -> LRel {
    match rel {
        LRel::Join { cond, left, right } => {
            let cond = match cond {
                LPred::Eq(a, b) => LPred::Eq(b.clone(), a.clone()),
                other => other.clone(),
            };
            LRel::Join {
                cond,
                left: left.clone(),
                right: right.clone(),
            }
        }
        LRel::LeftJoin { cond, left, right } => {
            let cond = match cond {
                LPred::Eq(a, b) => LPred::Eq(b.clone(), a.clone()),
                other => other.clone(),
            };
            LRel::LeftJoin {
                cond,
                left: left.clone(),
                right: right.clone(),
            }
        }
        LRel::Project { targets, input } => LRel::Project {
            targets: targets.clone(),
            input: Box::new(swap_join_cond(input)),
        },
        LRel::Filter { pred, input } => LRel::Filter {
            pred: pred.clone(),
            input: Box::new(swap_join_cond(input)),
        },
        other => other.clone(),
    }
}

// ── P1 strategies (research report §10; sqlsem/Lemmas.lean P1 block) ────

/// `WHERE c1 OR c2` → the two-branch UNION ALL rewrite, set-semantics equal
/// via `filter_or_union` + `project_union`. `project_union` is instantiated
/// by unification (`rw [project_union]`, no explicit target list): the target
/// list is whatever term appears in the unfolded goal, so the rewrite works
/// for both target-list emission forms (explicit list or the compact
/// `List.map VExpr.col (List.range n)` used by `ir.rs` full-range projects).
fn strategy_or_union(l1: &LRel, l2: &LRel) -> Result<ProofPlan, String> {
    let TopShape::Exprs {
        targets: t1,
        filter: f1,
        base: b1,
    } = decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?
    else {
        return Err("or-to-union-all: original side must be a projection".to_string());
    };
    let Some(LPred::Or(p, q)) = f1.as_ref() else {
        return Err("or-to-union-all: original WHERE must be a single top-level OR".to_string());
    };
    let LRel::Union { left, right } = l2 else {
        return Err("or-to-union-all: rewritten side is not a UNION".to_string());
    };
    let (
        TopShape::Exprs {
            targets: tl,
            filter: fl,
            base: bl,
        },
        TopShape::Exprs {
            targets: tr,
            filter: fr,
            base: br,
        },
    ) = (
        decompose(left).ok_or_else(|| "rewritten left branch is not a projection".to_string())?,
        decompose(right).ok_or_else(|| "rewritten right branch is not a projection".to_string())?,
    )
    else {
        return Err("or-to-union-all: rewritten branches must be projections".to_string());
    };
    if tl != *t1 || bl.as_ref() != b1.as_ref() || tr != *t1 || br.as_ref() != b1.as_ref() {
        return Err("or-to-union-all: branch targets/bases differ from the original".to_string());
    }
    let Some(pp) = fl else {
        return Err("or-to-union-all: left branch has no WHERE".to_string());
    };
    let Some(qq) = fr else {
        return Err("or-to-union-all: right branch has no WHERE".to_string());
    };
    if pp != **p || qq != **q {
        return Err("or-to-union-all: branch filters do not match the OR operands".to_string());
    }
    Ok(ProofPlan {
        theorem_name: "r_or_to_union_all_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: Vec::new(),
        tactics: vec![
            "intro db".to_string(),
            "simp only [qo, qr]".to_string(),
            format!(
                "rw [filter_or_union {} {}, project_union]",
                p.emit(),
                q.emit()
            ),
        ],
    })
}

/// `UNION` → `UNION ALL`: under set semantics both lower to the same `Union`
/// operator — the theorem is definitional.
fn strategy_union_all(l1: &LRel, l2: &LRel) -> Result<ProofPlan, String> {
    let LRel::Union {
        left: l1l,
        right: l1r,
    } = l1
    else {
        return Err("union-to-union-all: original side is not a UNION".to_string());
    };
    let LRel::Union {
        left: l2l,
        right: l2r,
    } = l2
    else {
        return Err("union-to-union-all: rewritten side is not a UNION".to_string());
    };
    if l1l != l2l || l1r != l2r {
        return Err(
            "union-to-union-all: UNION branches differ — set semantics covers only \
             branch-preserving rewrites"
                .to_string(),
        );
    }
    Ok(ProofPlan {
        theorem_name: "r_union_to_union_all_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: Vec::new(),
        tactics: vec!["intro db".to_string(), "rfl".to_string()],
    })
}

/// `WHERE x IN (SELECT y FROM t)` → `INNER JOIN … ON x = y`, projected back
/// to the outer columns — set-semantics equality via `join_project_filterin`.
///
/// The lemma's rewrite pattern is fixed as
/// `Join (Pred.eq (col ka) (col (la + kb))) a b` (outer key first). SQL text
/// may write the operands in either order, so when the emitted condition is
/// reversed the rewritten side is re-emitted with swapped operands
/// (`swap_join_cond` — semantics-preserving, `Pred.eq` is commutative);
/// otherwise `rw` would never match and the proof would fail.
fn strategy_in_join(l1: &LRel, l2: &LRel, env: &EnvBuilder) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("in-to-join: unexpected shapes".to_string());
    };
    if f1.is_some() || f2.is_some() {
        return Err("in-to-join: the IN must be the entire WHERE clause".to_string());
    }
    let LRel::FilterIn {
        ka,
        kb,
        input: ia,
        other: _ob,
    } = b1.as_ref()
    else {
        return Err(
            "in-to-join: original base must be a FilterIn (lowered IN subquery)".to_string(),
        );
    };
    let LRel::Join { cond, left, right } = b2.as_ref() else {
        return Err("in-to-join: rewritten base must be a JOIN".to_string());
    };
    let LRel::Table { field: fa } = ia.as_ref() else {
        return Err("in-to-join: IN side base must be a direct table".to_string());
    };
    let LRel::Table { field: fl } = left.as_ref() else {
        return Err("in-to-join: join's left side must be a direct table".to_string());
    };
    let LRel::Table { field: fr } = right.as_ref() else {
        return Err("in-to-join: join's right side must be a direct table".to_string());
    };
    let LPred::Eq(le, re) = cond else {
        return Err("in-to-join: join condition must be an equality".to_string());
    };
    let LExpr::Col(ckl) = le else {
        return Err("in-to-join: join condition left must be a column".to_string());
    };
    let LExpr::Col(ckr) = re else {
        return Err("in-to-join: join condition right must be a column".to_string());
    };
    if fl != fa {
        return Err("in-to-join: join's left side must match the IN side's table".to_string());
    }
    if t1 != t2 {
        return Err("in-to-join: target lists differ".to_string());
    }
    let (la, lb) = table_sizes(env, fa, fr)?;
    let reversed = *ckl == la + *kb && *ckr == *ka;
    if !((*ka == *ckl && *ckr == la + *kb) || reversed) {
        return Err("in-to-join: IN key and join key differ".to_string());
    }
    for t in [t1, t2] {
        for (i, tt) in t.iter().enumerate() {
            if tt != &LExpr::Col(i) {
                return Err(
                    "in-to-join: projection must be the full outer-column range in order"
                        .to_string(),
                );
            }
        }
        if t.len() != la {
            return Err("in-to-join: projection must cover the whole outer table".to_string());
        }
    }
    if *kb >= lb {
        return Err("in-to-join: inner key out of range".to_string());
    }
    let ts_lean = format!("(List.map VExpr.col (List.range {la}))");
    let tactics = vec![
        "intro db ⟨hok0, hok1⟩".to_string(),
        "simp only [qo, qr]".to_string(),
        format!(
            "rw [join_project_filterin {ka} {kb} {la} {lb} db.{fa} db.{fr} (by decide) (by decide) hok0.1 hok1.1 hok0.2 hok1.2]"
        ),
        format!(
            "have hin : ∀ r ∈ (FilterIn {ka} {kb} db.{fa} db.{fr}).rows, {ts_lean}.map (fun e => evalVe e r) = r := by"
        ),
        "  intro r hr".to_string(),
        format!("  have hr2 : r ∈ db.{fa}.rows := (Finset.mem_filter.mp hr).1"),
        format!("  exact pointwise_cols_id_range {la} r (hok0.2 r hr2)"),
        format!(
            "have hlen : {ts_lean}.length = (FilterIn {ka} {kb} db.{fa} db.{fr}).cols := by"
        ),
        "  simp [List.length_range, FilterIn, hok0.1]".to_string(),
        format!(
            "rw [project_cols_id {ts_lean} (FilterIn {ka} {kb} db.{fa} db.{fr}) hlen hin]"
        ),
    ];
    let side1 = if reversed {
        swap_join_cond(l2).emit()
    } else {
        l2.emit()
    };
    Ok(ProofPlan {
        theorem_name: "r_in_to_join_equiv".to_string(),
        side0: String::new(),
        side1,
        premises: table_ok_premises(env),
        tactics,
    })
}

/// `WHERE x NOT IN (SELECT y FROM t)` → `LEFT JOIN … WHERE right IS NULL`,
/// with BOTH NOT NULL premises extracted from the schema. A missing premise
/// refuses the case (the rewrite is genuinely wrong without them).
///
/// Like `strategy_in_join`, the join-condition operand order is normalized to
/// the lemma's `eq (col ka) (col (la + kb))` via `swap_join_cond`, and the
/// lemma arguments follow `filternotin_leftjoin_isnull`'s signature exactly:
/// `hka hkb hac hbc ha hb hnullb hnulla` — the row-length premises go to
/// `ha`/`hb`, the NOT-NULL premises to `hnullb` (inner key) / `hnulla`
/// (outer key), in that order.
fn strategy_notin_join(
    l1: &LRel,
    l2: &LRel,
    env: &EnvBuilder,
    schema: &LeanSchema,
) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("notin: unexpected shapes".to_string());
    };
    if f1.is_some() {
        return Err("notin: the NOT IN must be the entire WHERE clause".to_string());
    }
    let LRel::FilterNotIn {
        ka,
        kb,
        input: ia,
        other: _ob,
    } = b1.as_ref()
    else {
        return Err(
            "notin: original base must be a FilterNotIn (lowered NOT IN subquery)".to_string(),
        );
    };
    let LRel::LeftJoin { cond, left, right } = b2.as_ref() else {
        return Err(
            "notin: rewritten base must be a LEFT JOIN (the NOT IN rewrite's output form)"
                .to_string(),
        );
    };
    let Some(LPred::IsNull(isnull_e)) = f2.as_ref() else {
        return Err("notin: rewritten WHERE must be an IS NULL check on the join".to_string());
    };
    let LExpr::Col(ckr) = isnull_e else {
        return Err("notin: IS NULL must target a bare column".to_string());
    };
    let LPred::Eq(le, re) = cond else {
        return Err("notin: join condition must be an equality".to_string());
    };
    let LExpr::Col(ckl) = le else {
        return Err("notin: join condition left must be a column".to_string());
    };
    let LExpr::Col(ckr2) = re else {
        return Err("notin: join condition right must be a column".to_string());
    };
    let LRel::Table { field: fa } = ia.as_ref() else {
        return Err("notin: NOT IN side base must be a direct table".to_string());
    };
    let LRel::Table { field: fb } = right.as_ref() else {
        return Err("notin: join's right side must be a direct table".to_string());
    };
    let LRel::Table { field: fl } = left.as_ref() else {
        return Err("notin: join's left side must be a direct table".to_string());
    };
    if fl != fa {
        return Err("notin: join's left side must match the NOT IN side's table".to_string());
    }
    if t1 != t2 {
        return Err("notin: target lists differ".to_string());
    }
    let (la, lb) = table_sizes(env, fa, fb)?;
    let reversed = *ckl == la + *kb && *ckr2 == *ka;
    if !((*ka == *ckl && *ckr2 == la + *kb) || reversed) {
        return Err("notin: keys differ between the NOT IN and the join".to_string());
    }
    if *ckr != la + *kb {
        return Err(
            "notin: IS NULL column does not match the inner (right) table's key".to_string(),
        );
    }
    for t in [t1, t2] {
        for (i, tt) in t.iter().enumerate() {
            if tt != &LExpr::Col(i) {
                return Err("notin: projection must be the full outer-column range".to_string());
            }
        }
        if t.len() != la {
            return Err("notin: projection must cover the whole outer table".to_string());
        }
    }
    if *kb >= lb {
        return Err("notin: inner key out of range".to_string());
    }
    // NOT NULL premises, extracted from the schema — the heart of the theorem.
    let tbl_b = schema
        .find_table(fb)
        .ok_or_else(|| "notin: inner table missing from schema".to_string())?;
    let tbl_a = schema
        .find_table(fa)
        .ok_or_else(|| "notin: outer table missing from schema".to_string())?;
    if *kb >= tbl_b.columns.len() || *ka >= tbl_a.columns.len() {
        return Err("notin: key column out of schema range".to_string());
    }
    if !tbl_b.columns[*kb].not_null {
        return Err(
            "NOT NULL premise missing: the inner key column is nullable, so NOT IN and \
             LEFT JOIN+IS NULL diverge (a NULL key makes every row unknown)"
                .to_string(),
        );
    }
    if !tbl_a.columns[*ka].not_null {
        return Err(
            "NOT NULL premise missing: the outer key column is nullable, so LEFT JOIN+IS NULL \
             keeps NULL-key rows while NOT IN drops them"
                .to_string(),
        );
    }
    let ts_lean = format!("(List.map VExpr.col (List.range {la}))");
    let side1 = if reversed {
        swap_join_cond(l2).emit()
    } else {
        l2.emit()
    };
    let tactics = vec![
        "intro db ⟨hok0, hok1, hnb, hna⟩".to_string(),
        "simp only [qo, qr]".to_string(),
        format!(
            "rw [filternotin_leftjoin_isnull {ka} {kb} {la} {lb} db.{fa} db.{fb} (by decide) (by decide) hok0.1 hok1.1 hok0.2 hok1.2 hnb hna]"
        ),
        // FilterNotIn's rows are a `dite` (empty when the inner side has a
        // NULL key, else the anti-join filter). The theorem's own `hnb`
        // premise rules out that branch — eliminate it with `dite_eq_right`
        // (the same move the `filternotin_leftjoin_isnull` proof itself makes
        // via `dif_neg`) so `hr` becomes a plain `Finset.mem_filter`
        // membership.
        format!(
            "have hno : ¬ ∃ br ∈ db.{fb}.rows, br.getD {kb} none = none := by\n    rintro ⟨br, hbr, hb0⟩\n    exact hnb br hbr hb0"
        ),
        format!(
            "have hin : ∀ r ∈ (FilterNotIn {ka} {kb} db.{fa} db.{fb}).rows, {ts_lean}.map (fun e => evalVe e r) = r := by"
        ),
        "  intro r hr".to_string(),
        "  simp only [FilterNotIn, dite_eq_right hno] at hr".to_string(),
        format!("  have hr2 : r ∈ db.{fa}.rows := (Finset.mem_filter.mp hr).1"),
        format!("  exact pointwise_cols_id_range {la} r (hok0.2 r hr2)"),
        format!(
            "have hlen : {ts_lean}.length = (FilterNotIn {ka} {kb} db.{fa} db.{fb}).cols := by"
        ),
        "  simp [List.length_range, FilterNotIn, hok0.1]".to_string(),
        format!(
            "rw [project_cols_id {ts_lean} (FilterNotIn {ka} {kb} db.{fa} db.{fb}) hlen hin]"
        ),
    ];
    let mut premises = table_ok_premises(env);
    premises.push(format!("(∀ r ∈ db.{fb}.rows, r.getD {kb} none ≠ none)"));
    premises.push(format!("(∀ r ∈ db.{fa}.rows, r.getD {ka} none ≠ none)"));
    Ok(ProofPlan {
        theorem_name: "r_notin_to_antijoin_equiv".to_string(),
        side0: String::new(),
        side1,
        premises,
        tactics,
    })
}

/// `a || b` → `concat(a, b)` (A-mode `‖` ≡ DuckDB `concat`, NULL-as-empty).
fn strategy_concat(l1: &LRel, l2: &LRel) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("concat-align: unexpected shapes".to_string());
    };
    if f1.is_some() || f2.is_some() || b1 != b2 || t1.len() != t2.len() {
        return Err("concat-align: sides must be plain projections over the same base".to_string());
    }
    let mut differing = 0usize;
    for (a, b) in t1.iter().zip(t2.iter()) {
        if a == b {
            continue;
        }
        match (a, b) {
            (LExpr::ConcatA(x, y), LExpr::ConcatDd(x2, y2)) if x == x2 && y == y2 => {
                differing += 1;
            }
            _ => {
                return Err(
                    "concat-align: target pair is not an A-mode ‖ → concat rewrite".to_string(),
                )
            }
        }
    }
    if differing == 0 {
        return Err("concat-align: no ‖ → concat rewrite found in the targets".to_string());
    }
    let ts1 = emit_targets(&t1);
    let ts2 = emit_targets(&t2);
    Ok(ProofPlan {
        theorem_name: "r_concat_align_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: Vec::new(),
        tactics: vec![
            "intro db".to_string(),
            "simp only [qo, qr]".to_string(),
            format!(
                "rw [project_congr {ts1} {ts2} {} rfl (fun r _ => by simp [List.map_cons, List.map_nil, List.range_succ, concatA_concatDd_eval])]",
                b1.emit()
            ),
        ],
    })
}

/// `MOD(n, 0)` → `n` (A-mode zero-divisor guard).
fn strategy_mod_zero(l1: &LRel, l2: &LRel) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("mod-zero-guard: unexpected shapes".to_string());
    };
    if f1.is_some() || f2.is_some() || b1 != b2 || t1.len() != t2.len() {
        return Err(
            "mod-zero-guard: sides must be plain projections over the same base".to_string(),
        );
    }
    let mut differing = 0usize;
    for (a, b) in t1.iter().zip(t2.iter()) {
        if a == b {
            continue;
        }
        match (a, b) {
            (LExpr::ModA(x, y), other) if **y == LExpr::Lit(LDom::Int(0)) && *other == **x => {
                differing += 1;
            }
            _ => {
                return Err("mod-zero-guard: target pair is not a MOD(n, 0) → n rewrite".to_string())
            }
        }
    }
    if differing == 0 {
        return Err("mod-zero-guard: no MOD(n, 0) → n rewrite found".to_string());
    }
    let ts1 = emit_targets(&t1);
    let ts2 = emit_targets(&t2);
    Ok(ProofPlan {
        theorem_name: "r_mod_zero_guard_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: Vec::new(),
        tactics: vec![
            "intro db".to_string(),
            "simp only [qo, qr]".to_string(),
            format!(
                "rw [project_congr {ts1} {ts2} {} rfl (fun r _ => by simp [List.map_cons, List.map_nil, List.range_succ, modA_zero_eval])]",
                b1.emit()
            ),
        ],
    })
}

/// `NVL(a, b)` → `COALESCE(a, b)` (2-arg): both lower to the same NVL cell —
/// the theorem is definitional.
fn strategy_nvl_coalesce(l1: &LRel, l2: &LRel) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("nvl-to-coalesce: unexpected shapes".to_string());
    };
    if f1 != f2 || b1 != b2 {
        return Err("nvl-to-coalesce: filters or bases differ".to_string());
    }
    if t1 != t2 {
        return Err(
            "nvl-to-coalesce: target lists differ (2-arg COALESCE lowers identically to NVL)"
                .to_string(),
        );
    }
    Ok(ProofPlan {
        theorem_name: "r_nvl_to_coalesce_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: Vec::new(),
        tactics: vec!["intro db".to_string(), "rfl".to_string()],
    })
}

/// DECODE(s, w, t, …, d) → the nested `CASE WHEN s = w …` chain: both sides
/// lower to identical `caseEq` chains (NULL patterns refused at lowering).
fn strategy_decode(l1: &LRel, l2: &LRel) -> Result<ProofPlan, String> {
    let (
        TopShape::Exprs {
            targets: t1,
            filter: f1,
            base: b1,
        },
        TopShape::Exprs {
            targets: t2,
            filter: f2,
            base: b2,
        },
    ) = (
        decompose(l1).ok_or_else(|| "pair is not a projection".to_string())?,
        decompose(l2).ok_or_else(|| "pair is not a projection".to_string())?,
    )
    else {
        return Err("decode-to-case: unexpected shapes".to_string());
    };
    if f1 != f2 || b1 != b2 {
        return Err("decode-to-case: filters or bases differ".to_string());
    }
    if t1 != t2 {
        return Err(
            "decode-to-case: target lists differ — DECODE and the rewritten CASE must \
             lower to identical caseEq chains"
                .to_string(),
        );
    }
    Ok(ProofPlan {
        theorem_name: "r_decode_to_case_equiv".to_string(),
        side0: String::new(),
        side1: String::new(),
        premises: Vec::new(),
        tactics: vec!["intro db".to_string(), "rfl".to_string()],
    })
}

/// The column counts of two env tables (by field name), for the offset checks.
fn table_sizes(env: &EnvBuilder, fa: &str, fb: &str) -> Result<(usize, usize), String> {
    let la = env
        .fields
        .iter()
        .find(|(f, _, _)| f == fa)
        .map(|(_, _, c)| *c)
        .ok_or_else(|| "outer table not in env".to_string())?;
    let lb = env
        .fields
        .iter()
        .find(|(f, _, _)| f == fb)
        .map(|(_, _, c)| *c)
        .ok_or_else(|| "inner table not in env".to_string())?;
    Ok((la, lb))
}

// ── Module assembly ──────────────────────────────────────────────────────

fn assemble(
    env: &EnvBuilder,
    orig_sql: &str,
    rew_sql: &str,
    rule: &str,
    plan: &ProofPlan,
) -> String {
    let mut out = String::new();
    out.push_str("import Sqlsem\n\nopen Sqlsem\n\n");
    out.push_str("/-! Generated by ogsql2lean (metamorphosis `crates/lean`). DO NOT EDIT.\n\n");
    out.push_str(&format!("Rewrite rule: `{rule}`.\n\n"));
    out.push_str("A green `lake build` of this file means the equivalence theorem below is\n");
    out.push_str("kernel-checked: no `sorry`, no `axiom`, no unverifiable shortcut.\n-/\n\n");

    out.push_str("/-- Database instance for this verification: one field per base table. -/\n");
    out.push_str("structure Env0 where\n");
    for (field, key, cols) in &env.fields {
        out.push_str(&format!("  /-- table `{key}` ({cols} columns) -/\n"));
        out.push_str(&format!("  {field} : TypedRelation\n"));
    }
    out.push('\n');

    out.push_str(&format!(
        "/-- Original query.\n\n```sql\n{}\n``` -/\n",
        orig_sql.trim()
    ));
    out.push_str("def qo (db : Env0) : TypedRelation :=\n");
    out.push_str(&format!("  {}\n\n", plan.side0));
    out.push_str(&format!(
        "/-- Rewritten query.\n\n```sql\n{}\n``` -/\n",
        rew_sql.trim()
    ));
    out.push_str("def qr (db : Env0) : TypedRelation :=\n");
    out.push_str(&format!("  {}\n\n", plan.side1));

    let premise_clause = match plan.premises.len() {
        0 => String::new(),
        1 => format!("{} → ", plan.premises[0]),
        _ => format!("({}) → ", plan.premises.join(" ∧ ")),
    };
    out.push_str(&format!(
        "theorem {} : ∀ (db : Env0), {}qo db = qr db := by\n",
        plan.theorem_name, premise_clause
    ));
    for t in &plan.tactics {
        out.push_str(&format!("  {t}\n"));
    }
    out
}
