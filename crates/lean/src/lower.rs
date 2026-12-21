//! Lowering: ogsql-parser `Statement::Select` → [`LRel`] IR.
//!
//! SPJ subset (see research report §6): base tables, INNER JOIN, WHERE with
//! comparison / AND / OR / NOT / IS NULL / BETWEEN, projection of column refs
//! and whitelisted expressions, UNION / UNION ALL (set semantics). Everything
//! else is refused with a precise [`LeanError::Unsupported`] reason — the
//! datadog-sqleq discipline of "refuse rather than mistranslate".
//!
//! Lowering order mirrors SQL semantics: FROM → WHERE → SELECT, so a filter's
//! column indices refer to the *base* row layout, and the emitted Lean term is
//! `Project ts (Filter p base)`.

use ogsql_parser::ast::{
    Expr, Ident, JoinType, Literal, SelectStatement, SelectTarget, SetOperation, Statement,
    TableRef,
};

use crate::error::{unsupported, LeanError, LeanResult};
use crate::ir::{LDom, LExpr, LPred, LRel};
use crate::schema::LeanSchema;

/// One base table in the current FROM scope.
#[derive(Debug, Clone)]
struct TableCtx {
    /// Lookup key for qualified references: alias, or bare table name.
    alias_key: String,
    /// Canonical (lowercase) schema table key.
    table_key: String,
    /// Row offset of this table's first column (JOIN layout).
    offset: usize,
    /// Number of columns.
    col_count: usize,
}

/// Accumulated environment: one field per distinct base table across both
/// sides of the rewrite pair (shared so `qo`/`qr` reference the same `db`).
#[derive(Debug, Default)]
pub struct EnvBuilder {
    /// (field, canonical table key, column count) in first-seen order.
    pub fields: Vec<(String, String, usize)>,
}

impl EnvBuilder {
    fn intern(&mut self, table_key: &str, col_count: usize) -> String {
        if let Some((field, _, _)) = self.fields.iter().find(|(_, k, _)| k == table_key) {
            return field.clone();
        }
        let base = sanitize_field(table_key);
        let mut field = base.clone();
        let mut n = 2usize;
        while self.fields.iter().any(|(f, _, _)| f == &field) {
            field = format!("{base}{n}");
            n += 1;
        }
        self.fields
            .push((field.clone(), table_key.to_string(), col_count));
        field
    }
}

/// Sanitize a table name into a Lean structure field identifier.
fn sanitize_field(table_key: &str) -> String {
    const LEAN_KEYWORDS: &[&str] = &[
        "let",
        "in",
        "end",
        "fun",
        "def",
        "do",
        "match",
        "if",
        "then",
        "else",
        "where",
        "with",
        "by",
        "have",
        "show",
        "assume",
        "intro",
        "exact",
        "rw",
        "simp",
        "apply",
        "refine",
        "case",
        "theorem",
        "axiom",
        "structure",
        "class",
        "instance",
        "deriving",
        "import",
        "open",
        "set",
        "eval",
        "unfold",
        "calc",
        "obtain",
        "rcases",
        "exists",
        "forall",
        "variable",
        "section",
        "namespace",
        "abbrev",
        "sorry",
        "admit",
    ];
    let mut s: String = table_key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.is_empty() || s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s = format!("t_{s}");
    }
    if LEAN_KEYWORDS.contains(&s.as_str()) {
        s = format!("t_{s}");
    }
    s
}

/// Per-statement lowering context.
struct LowerCtx<'a> {
    schema: &'a LeanSchema,
    tables: Vec<TableCtx>,
    /// The rewrite rule id — selects dialect-specific expression semantics
    /// (`concat-align`: `||` is A-mode, `concat()` is DuckDB; `mod-zero-guard`:
    /// `MOD(n, 0)` is A-mode). Other rules keep the standard semantics.
    rule: Option<&'a str>,
}

/// Lower a full statement; only `Statement::Select` is in the slice.
pub fn lower_statement(
    stmt: &Statement,
    schema: &LeanSchema,
    env: &mut EnvBuilder,
    rule: Option<&str>,
) -> LeanResult<LRel> {
    let select = match stmt {
        Statement::Select(s) => &s.node,
        _ => return Err(unsupported("statement is not a SELECT")),
    };
    lower_select(select, schema, env, rule)
}

fn lower_select(
    stmt: &SelectStatement,
    schema: &LeanSchema,
    env: &mut EnvBuilder,
    rule: Option<&str>,
) -> LeanResult<LRel> {
    refuse_non_spj_select(stmt)?;

    let main_rel = lower_core(stmt, schema, env, rule)?;
    match &stmt.set_operation {
        None => Ok(main_rel),
        // UNION and UNION ALL both lower to `Union`: under set semantics both
        // are set union; the bag-multiplicity difference is out of scope and
        // is exactly what the research report flags about
        // `union-to-union-all` (Safe 标注存疑).
        Some(SetOperation::Union { right, .. }) => {
            let right_rel = lower_select(right, schema, env, rule)?;
            // `Sqlsem.Union` unions row sets without a width check, so a
            // width mismatch must be refused at lowering — otherwise two
            // relations of different arity would be certified `Equivalent`
            // over rows of mixed width (the model leaves row-width
            // conformance to the `TableOK` premise, which never fires here).
            let w1 = rel_width(&main_rel, env);
            let w2 = rel_width(&right_rel, env);
            if let (Some(a), Some(b)) = (w1, w2) {
                if a != b {
                    return Err(unsupported(format!(
                        "UNION branch width mismatch ({a} vs {b} columns)"
                    )));
                }
            }
            Ok(LRel::Union {
                left: Box::new(main_rel),
                right: Box::new(right_rel),
            })
        }
        Some(_) => Err(unsupported("INTERSECT / EXCEPT set operation")),
    }
}

/// Infer the output width (column count) of a lowered relation, used for the
/// UNION width-mismatch refusal. Table widths come from the env's interned
/// column counts; every operator's width follows structurally. `None` only if
/// a table field is missing from the env (cannot happen for lowered IR).
fn rel_width(rel: &LRel, env: &EnvBuilder) -> Option<usize> {
    match rel {
        LRel::Table { field } => env
            .fields
            .iter()
            .find(|(f, _, _)| f == field)
            .map(|(_, _, c)| *c),
        LRel::Filter { input, .. }
        | LRel::FilterIn { input, .. }
        | LRel::FilterNotIn { input, .. } => rel_width(input, env),
        LRel::Project { targets, .. } => Some(targets.len()),
        LRel::ProjectStar { input } => rel_width(input, env),
        LRel::Join { left, right, .. } | LRel::LeftJoin { left, right, .. } => {
            Some(rel_width(left, env)? + rel_width(right, env)?)
        }
        LRel::Union { left, .. } => rel_width(left, env),
    }
}

/// Refuse every feature outside the SPJ slice, with a named reason.
fn refuse_non_spj_select(stmt: &SelectStatement) -> LeanResult<()> {
    let refuse = |what: &str| -> LeanResult<()> { Err(unsupported(what)) };
    if stmt.with.is_some() {
        refuse("CTE (WITH clause)")?;
    }
    if !stmt.distinct_on.is_empty() {
        refuse("DISTINCT ON")?;
    }
    if stmt.into_targets.is_some() || stmt.into_table.is_some() || stmt.bulk_collect {
        refuse("SELECT INTO / BULK COLLECT")?;
    }
    if stmt.connect_by.is_some() || stmt.order_siblings {
        refuse("CONNECT BY (hierarchical query)")?;
    }
    if !stmt.window_clause.is_empty() {
        refuse("named window definitions")?;
    }
    if !stmt.group_by.is_empty() {
        refuse("GROUP BY (aggregation out of slice)")?;
    }
    if stmt.having.is_some() {
        refuse("HAVING (aggregation out of slice)")?;
    }
    if !stmt.order_by.is_empty() {
        refuse("ORDER BY (unordered model)")?;
    }
    if stmt.limit.is_some() || stmt.offset.is_some() || stmt.fetch.is_some() {
        refuse("LIMIT / OFFSET / FETCH (unordered model)")?;
    }
    if stmt.lock_clause.is_some() {
        refuse("FOR UPDATE / FOR SHARE locking clause")?;
    }
    if stmt.raw_body.is_some() {
        refuse("raw body (VALUES / DML in CTE)")?;
    }
    Ok(())
}

/// Lower the SELECT core: FROM → WHERE → targets (no set operation).
fn lower_core(
    stmt: &SelectStatement,
    schema: &LeanSchema,
    env: &mut EnvBuilder,
    rule: Option<&str>,
) -> LeanResult<LRel> {
    let mut tables: Vec<TableCtx> = Vec::new();
    let base = lower_from(&stmt.from, schema, env, 0, &mut tables)?;
    let mut ctx = LowerCtx {
        schema,
        tables,
        rule,
    };

    // IN / NOT IN subqueries lower to dedicated operators (not predicates);
    // they must be the ENTIRE WHERE clause for the thin slice.
    let in_sub = match &stmt.where_clause {
        Some(Expr::InSubquery {
            expr,
            subquery,
            negated,
        }) => Some((expr, subquery, negated)),
        _ => None,
    };
    if let Some((expr, subquery, negated)) = in_sub {
        let ka = resolve_column(outer_col(expr)?, &ctx)?;
        if subquery.from.len() != 1 {
            return Err(unsupported("IN subquery over multiple/joined FROM tables"));
        }
        if matches!(subquery.from[0], TableRef::Join { .. }) {
            return Err(unsupported("IN subquery over a join"));
        }
        if !subquery.group_by.is_empty() || subquery.having.is_some() {
            return Err(unsupported("aggregation inside IN subquery"));
        }
        if subquery.set_operation.is_some() {
            return Err(unsupported("set operation inside IN subquery"));
        }
        if subquery.where_clause.is_some() {
            return Err(unsupported("WHERE inside IN subquery (P1 boundary)"));
        }
        // The subquery must satisfy the SAME SPJ slice as the main query.
        // Without this, ORDER BY / LIMIT / OFFSET / FETCH / SELECT INTO /
        // DISTINCT ON / FOR UPDATE inside the subquery would be silently
        // dropped while the kernel still certifies `Equivalent` — a FALSE
        // POSITIVE (the rewrite pair is genuinely inequivalent, e.g. an
        // `IN (SELECT … ORDER BY … LIMIT 1)` only matches one row while the
        // join matches all of them). The clause-specific refusals above stay
        // first so aggregation / WHERE / set-ops keep their more precise
        // messages; this catches everything else the main query refuses.
        refuse_non_spj_select(subquery)?;
        let mut sub_tables: Vec<TableCtx> = Vec::new();
        let other = lower_from(&subquery.from, schema, env, 0, &mut sub_tables)?;
        if !matches!(other, LRel::Table { .. }) {
            return Err(unsupported("IN subquery FROM is not a direct table"));
        }
        // The inner relation stays the BARE table: `FilterIn` / `FilterNotIn`
        // read the inner rows by column index, so the subquery's projection is
        // carried by `kb` alone. A `Project` node inside `other` would (a)
        // break the `join_project_filterin` / `filternotin_leftjoin_isnull`
        // rewrite patterns (they instantiate the inner relation directly) and
        // (b) shrink the row width the `kb` index reads into.
        //
        // The subquery target resolves against the SUBQUERY's scope —
        // resolving it against the outer scope would silently pick a
        // same-named outer column and mis-index the inner rows.
        if subquery.targets.len() != 1 {
            return Err(unsupported("IN subquery must select exactly one column"));
        }
        let SelectTarget::Expr(target_e, _alias) = &subquery.targets[0] else {
            return Err(unsupported("IN subquery target is not a projection"));
        };
        let mut sub_ctx = LowerCtx {
            schema,
            tables: sub_tables,
            rule,
        };
        let LExpr::Col(kb) = lower_vexpr(target_e, &mut sub_ctx)? else {
            return Err(unsupported("IN subquery target is not a bare column"));
        };
        let rel = match negated {
            false => LRel::FilterIn {
                ka,
                kb,
                input: Box::new(base),
                other: Box::new(other),
            },
            true => LRel::FilterNotIn {
                ka,
                kb,
                input: Box::new(base),
                other: Box::new(other),
            },
        };
        return lower_targets(&stmt.targets, &mut ctx, rel);
    }

    let mut rel = base;
    if let Some(w) = &stmt.where_clause {
        let pred = lower_pred(w, &mut ctx)?;
        rel = LRel::Filter {
            pred,
            input: Box::new(rel),
        };
    }
    rel = lower_targets(&stmt.targets, &mut ctx, rel)?;
    Ok(rel)
}

/// The IN-subquery's outer expression must be a bare column reference.
fn outer_col(expr: &Expr) -> LeanResult<&[Ident]> {
    match expr {
        Expr::ColumnRef(name) if !name.is_empty() && name[0].value != "*" => Ok(name),
        _ => Err(unsupported(
            "IN-subquery outer expression must be a bare column",
        )),
    }
}

/// Lower the FROM clause; returns the base relation and fills `tables`.
fn lower_from(
    from: &[TableRef],
    schema: &LeanSchema,
    env: &mut EnvBuilder,
    offset: usize,
    tables: &mut Vec<TableCtx>,
) -> LeanResult<LRel> {
    if from.len() != 1 {
        return Err(unsupported("comma-separated FROM (cross join)"));
    }
    lower_table_ref(&from[0], schema, env, offset, tables)
}

fn lower_table_ref(
    tr: &TableRef,
    schema: &LeanSchema,
    env: &mut EnvBuilder,
    offset: usize,
    tables: &mut Vec<TableCtx>,
) -> LeanResult<LRel> {
    match tr {
        TableRef::Table { name, alias, .. } => {
            let raw = object_name_str(name);
            let table = schema
                .find_table(&raw)
                .ok_or_else(|| LeanError::Unresolved {
                    reason: format!("table '{raw}' not found in schema"),
                })?;
            let col_count = table.columns.len();
            let field = env.intern(&table.name, col_count);
            let alias_key = alias
                .as_ref()
                .map(|a| a.value.to_lowercase())
                .unwrap_or_else(|| last_component(&raw).to_lowercase());
            if tables.iter().any(|t| t.alias_key == alias_key) {
                return Err(unsupported(format!("duplicate table alias '{alias_key}'")));
            }
            tables.push(TableCtx {
                alias_key,
                table_key: table.name.clone(),
                offset,
                col_count,
            });
            Ok(LRel::Table { field })
        }
        TableRef::Join {
            left,
            right,
            join_type,
            condition,
            natural,
            using_columns,
        } => {
            if *natural || !using_columns.is_empty() {
                return Err(unsupported("NATURAL JOIN / USING"));
            }
            if !matches!(join_type, JoinType::Inner | JoinType::Left) {
                return Err(unsupported(format!(
                    "{} JOIN (outer joins out of slice; only the NOT IN rewrite's LEFT JOIN is modeled)",
                    join_type_label(join_type)
                )));
            }
            let left_rel = lower_table_ref(left, schema, env, offset, tables)?;
            let left_end = tables
                .last()
                .map(|t| t.offset + t.col_count)
                .unwrap_or(offset);
            let right_rel = lower_table_ref(right, schema, env, left_end, tables)?;
            let Some(cond) = condition else {
                return Err(unsupported("CROSS JOIN (no join condition)"));
            };
            let mut ctx = LowerCtx {
                schema,
                tables: tables.clone(),
                rule: None,
            };
            let pred = lower_pred(cond, &mut ctx)?;
            if matches!(join_type, JoinType::Inner) {
                Ok(LRel::Join {
                    cond: pred,
                    left: Box::new(left_rel),
                    right: Box::new(right_rel),
                })
            } else {
                Ok(LRel::LeftJoin {
                    cond: pred,
                    left: Box::new(left_rel),
                    right: Box::new(right_rel),
                })
            }
        }
        TableRef::Subquery { .. } => Err(unsupported("derived table (FROM subquery)")),
        TableRef::Values { .. } => Err(unsupported("FROM (VALUES …)")),
        TableRef::FunctionCall { .. } => Err(unsupported("table function in FROM")),
        TableRef::Pivot { .. } | TableRef::Unpivot { .. } => Err(unsupported("PIVOT / UNPIVOT")),
    }
}

fn join_type_label(t: &JoinType) -> &'static str {
    match t {
        JoinType::Inner => "INNER",
        JoinType::Left => "LEFT",
        JoinType::Right => "RIGHT",
        JoinType::Full => "FULL",
        JoinType::Cross => "CROSS",
    }
}

fn object_name_str(name: &[Ident]) -> String {
    name.iter()
        .map(|i| i.value.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

fn last_component(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Lower the SELECT target list.
fn lower_targets(targets: &[SelectTarget], ctx: &mut LowerCtx<'_>, base: LRel) -> LeanResult<LRel> {
    // Wildcard: only for a single-table scope with no other targets.
    if let [SelectTarget::Star(prefix)] = targets {
        if ctx.tables.len() != 1 {
            return Err(unsupported("wildcard (SELECT *) over a join"));
        }
        if let Some(p) = prefix {
            let key = p.value.to_lowercase();
            if ctx.tables[0].alias_key != key {
                return Err(unsupported(format!(
                    "qualified wildcard '{}.*' does not match the single FROM table",
                    key
                )));
            }
        }
        return Ok(LRel::ProjectStar {
            input: Box::new(base),
        });
    }

    let mut ts = Vec::with_capacity(targets.len());
    for t in targets {
        match t {
            SelectTarget::Expr(e, _alias) => {
                // Target aliases do not affect value semantics under set
                // semantics; output names are carried by the schema, not the IR.
                ts.push(lower_vexpr(e, ctx)?);
            }
            SelectTarget::Star(_) => {
                return Err(unsupported("wildcard mixed with explicit targets"));
            }
        }
    }
    Ok(LRel::Project {
        targets: ts,
        input: Box::new(base),
    })
}

/// Lower a WHERE expression into a three-valued [`LPred`].
fn lower_pred(e: &Expr, ctx: &mut LowerCtx<'_>) -> LeanResult<LPred> {
    match e {
        Expr::BinaryOp { left, op, right } => match op.as_str() {
            "AND" => Ok(LPred::And(
                Box::new(lower_pred(left, ctx)?),
                Box::new(lower_pred(right, ctx)?),
            )),
            "OR" => Ok(LPred::Or(
                Box::new(lower_pred(left, ctx)?),
                Box::new(lower_pred(right, ctx)?),
            )),
            "=" => Ok(LPred::Eq(lower_vexpr(left, ctx)?, lower_vexpr(right, ctx)?)),
            "<" => Ok(LPred::Lt(lower_vexpr(left, ctx)?, lower_vexpr(right, ctx)?)),
            "<=" => Ok(LPred::Le(lower_vexpr(left, ctx)?, lower_vexpr(right, ctx)?)),
            ">" => Ok(LPred::Gt(lower_vexpr(left, ctx)?, lower_vexpr(right, ctx)?)),
            ">=" => Ok(LPred::Ge(lower_vexpr(left, ctx)?, lower_vexpr(right, ctx)?)),
            "<>" | "!=" => Ok(LPred::Not(Box::new(LPred::Eq(
                lower_vexpr(left, ctx)?,
                lower_vexpr(right, ctx)?,
            )))),
            other => Err(unsupported(format!(
                "binary operator '{other}' in predicate"
            ))),
        },
        Expr::UnaryOp { op, expr } if op == "NOT" => {
            Ok(LPred::Not(Box::new(lower_pred(expr, ctx)?)))
        }
        Expr::IsNull { expr, negated } => {
            let p = LPred::IsNull(lower_vexpr(expr, ctx)?);
            Ok(if *negated { LPred::Not(Box::new(p)) } else { p })
        }
        Expr::Between {
            expr,
            low,
            high,
            negated,
        } => {
            let p = LPred::Between(
                lower_vexpr(expr, ctx)?,
                lower_vexpr(low, ctx)?,
                lower_vexpr(high, ctx)?,
            );
            Ok(if *negated { LPred::Not(Box::new(p)) } else { p })
        }
        Expr::Parenthesized(inner) => lower_pred(inner, ctx),
        other => Err(unsupported(format!(
            "predicate form {} (subqueries / LIKE / IN-list out of slice)",
            short_form(other)
        ))),
    }
}

/// Lower a value expression into a [`LExpr`].
fn lower_vexpr(e: &Expr, ctx: &mut LowerCtx<'_>) -> LeanResult<LExpr> {
    match e {
        Expr::ColumnRef(name) => resolve_column(name, ctx).map(LExpr::Col),
        Expr::ColumnRefOuterJoin(_) => Err(unsupported("Oracle (+) outer-join marker")),
        Expr::Literal(lit) => lower_literal(lit),
        Expr::BinaryOp { left, op, right } => {
            let l = lower_vexpr(left, ctx)?;
            let r = lower_vexpr(right, ctx)?;
            match op.as_str() {
                "+" => Ok(LExpr::Add(Box::new(l), Box::new(r))),
                "-" => Ok(LExpr::Sub(Box::new(l), Box::new(r))),
                "*" => Ok(LExpr::Mul(Box::new(l), Box::new(r))),
                "%" => Ok(LExpr::Mod(Box::new(l), Box::new(r))),
                "||" => {
                    if ctx.rule == Some("concat-align") {
                        Ok(LExpr::ConcatA(Box::new(l), Box::new(r)))
                    } else {
                        Ok(LExpr::Concat(Box::new(l), Box::new(r)))
                    }
                }
                other => Err(unsupported(format!(
                    "binary operator '{other}' in value expression (division semantics not modeled)"
                ))),
            }
        }
        Expr::UnaryOp { op, expr } if op == "-" => match expr.as_ref() {
            // Fold `-<integer literal>` into a negative literal.
            Expr::Literal(Literal::Integer(i)) => Ok(LExpr::Lit(LDom::Int(-i))),
            _ => Err(unsupported("unary minus on a non-literal")),
        },
        Expr::FunctionCall { name, args, .. } => {
            let fname = name
                .last()
                .map(|i| i.value.to_lowercase())
                .unwrap_or_default();
            match fname.as_str() {
                "concat" if args.len() == 2 && ctx.rule == Some("concat-align") => {
                    Ok(LExpr::ConcatDd(
                        Box::new(lower_vexpr(&args[0], ctx)?),
                        Box::new(lower_vexpr(&args[1], ctx)?),
                    ))
                }
                "mod" if args.len() == 2 && ctx.rule == Some("mod-zero-guard") => {
                    let a = lower_vexpr(&args[0], ctx)?;
                    let b = lower_vexpr(&args[1], ctx)?;
                    if b == LExpr::Lit(LDom::Int(0)) {
                        Ok(LExpr::ModA(Box::new(a), Box::new(b)))
                    } else {
                        Err(unsupported(
                            "MOD guard theorem covers only the zero divisor",
                        ))
                    }
                }
                "nvl" | "coalesce" if args.len() == 2 => Ok(LExpr::Nvl(
                    Box::new(lower_vexpr(&args[0], ctx)?),
                    Box::new(lower_vexpr(&args[1], ctx)?),
                )),
                "decode" if args.len() >= 3 => {
                    // DECODE(s, w1, t1, w2, t2, …, d): nested caseEq chains.
                    // NULL pattern arguments are refused — the NULL=NULL match
                    // behavior of DECODE is outside the modeled fragment.
                    let subject = lower_vexpr(&args[0], ctx)?;
                    let tail = &args[1..];
                    if tail.len() % 2 != 1 {
                        return Err(unsupported(
                            "DECODE needs an odd number of pattern/result/default args",
                        ));
                    }
                    let mut pairs: Vec<(LExpr, LExpr)> = Vec::new();
                    let mut i = 0;
                    while i + 1 < tail.len() {
                        let w = match &tail[i] {
                            Expr::Literal(Literal::Null) => {
                                return Err(unsupported(
                                    "DECODE with NULL pattern arguments (outside the modeled                                      fragment: DECODE's NULL=NULL match)",
                                ))
                            }
                            Expr::Literal(lit) => lower_literal(lit)?,
                            other => {
                                return Err(unsupported(format!(
                                    "DECODE pattern {} is not a literal (only non-NULL literals                                      are modeled)",
                                    short_form(other)
                                )))
                            }
                        };
                        pairs.push((w, lower_vexpr(&tail[i + 1], ctx)?));
                        i += 2;
                    }
                    let default = lower_vexpr(&tail[tail.len() - 1], ctx)?;
                    let mut acc = default;
                    for (w, t) in pairs.iter().rev() {
                        acc = LExpr::CaseEq(
                            Box::new(subject.clone()),
                            Box::new(w.clone()),
                            Box::new(t.clone()),
                            Box::new(acc),
                        );
                    }
                    Ok(acc)
                }
                "substr" | "substring" | "sysdate" => Err(unsupported(format!(
                    "function '{fname}' outside the modeled slice (string slicing / date domain)"
                ))),
                _ => Err(unsupported(format!(
                    "function '{fname}' not in the expression whitelist"
                ))),
            }
        }
        // Simple CASE with an operand: CASE s WHEN w1 THEN t1 … ELSE d END →
        // nested caseEq chains (the same shape DECODE lowers to; the 3VL eq3
        // gives NULL-subject/NULL-pattern → else, matching simple CASE).
        Expr::Case {
            operand: Some(subj),
            whens,
            else_expr,
        } if !whens.is_empty() => {
            let subj_l = lower_vexpr(subj, ctx)?;
            let mut pairs: Vec<(LExpr, LExpr)> = Vec::new();
            for when in whens {
                let w = match &when.condition {
                    Expr::Literal(Literal::Null) => {
                        return Err(unsupported(
                            "simple CASE with NULL pattern arguments (outside the modeled                              fragment: DECODE's NULL=NULL match)",
                        ))
                    }
                    Expr::Literal(lit) => lower_literal(lit)?,
                    other => {
                        return Err(unsupported(format!(
                            "simple-CASE pattern {} is not a literal (only non-NULL literals                              are modeled)",
                            short_form(other)
                        )))
                    }
                };
                pairs.push((w, lower_vexpr(&when.result, ctx)?));
            }
            let default = match else_expr {
                Some(d) => lower_vexpr(d, ctx)?,
                None => LExpr::NullLit,
            };
            let mut acc = default;
            for (w, t) in pairs.iter().rev() {
                acc = LExpr::CaseEq(
                    Box::new(subj_l.clone()),
                    Box::new(w.clone()),
                    Box::new(t.clone()),
                    Box::new(acc),
                );
            }
            Ok(acc)
        }
        // The IS-NULL CASE shape: CASE WHEN e IS NULL THEN t ELSE f END.
        // (f ≠ e is allowed — a *wrong* rewrite still emits; the proof
        // strategy refuses it.)
        Expr::Case {
            operand: None,
            whens,
            else_expr: Some(else_e),
        } if whens.len() == 1 => {
            let when = &whens[0];
            if let Expr::IsNull {
                expr,
                negated: false,
            } = &when.condition
            {
                return Ok(LExpr::CaseWhen(
                    Box::new(lower_vexpr(expr, ctx)?),
                    Box::new(lower_vexpr(&when.result, ctx)?),
                    Box::new(lower_vexpr(else_e, ctx)?),
                ));
            }
            Err(unsupported(
                "general CASE expression (condition not of the form `e IS NULL`)",
            ))
        }
        Expr::Parenthesized(inner) => lower_vexpr(inner, ctx),
        other => Err(unsupported(format!(
            "value expression {} out of slice",
            short_form(other)
        ))),
    }
}

fn lower_literal(lit: &Literal) -> LeanResult<LExpr> {
    Ok(match lit {
        Literal::Integer(i) => LExpr::Lit(LDom::Int(*i)),
        Literal::String(s) => LExpr::Lit(LDom::Str(s.clone())),
        Literal::Boolean(b) => LExpr::Lit(LDom::Bool(*b)),
        Literal::Null => LExpr::NullLit,
        other => {
            return Err(unsupported(format!(
                "literal {} (float / hex / bit-string out of slice)",
                short_form(other)
            )))
        }
    })
}

/// Resolve a column reference against the FROM scope; returns the row
/// position (offset-aware for JOIN layouts).
fn resolve_column(name: &[Ident], ctx: &LowerCtx<'_>) -> LeanResult<usize> {
    match name.len() {
        1 => {
            if name[0].value == "*" {
                return Err(unsupported("wildcard in expression position"));
            }
            let col = name[0].value.to_lowercase();
            let mut found: Option<usize> = None;
            for t in &ctx.tables {
                let table = ctx.schema.find_table(&t.table_key);
                if let Some(table) = table {
                    if let Some(idx) = table.column_index(&col) {
                        if found.is_some() {
                            return Err(unsupported(format!(
                                "ambiguous column '{col}' (present in multiple FROM tables)"
                            )));
                        }
                        found = Some(t.offset + idx);
                    }
                }
            }
            found.ok_or_else(|| LeanError::Unresolved {
                reason: format!("column '{col}' not found in any FROM table"),
            })
        }
        2 => {
            let key = name[0].value.to_lowercase();
            let t = ctx
                .tables
                .iter()
                .find(|t| t.alias_key == key)
                .ok_or_else(|| LeanError::Unresolved {
                    reason: format!("table or alias '{}' not in FROM scope", name[0].value),
                })?;
            let table =
                ctx.schema
                    .find_table(&t.table_key)
                    .ok_or_else(|| LeanError::Unresolved {
                        reason: format!("table '{}' not found in schema", t.table_key),
                    })?;
            let idx = table
                .column_index(&name[1].value)
                .ok_or_else(|| LeanError::Unresolved {
                    reason: format!(
                        "column '{}.{}' not found in schema",
                        name[0].value, name[1].value
                    ),
                })?;
            Ok(t.offset + idx)
        }
        n => Err(unsupported(format!(
            "{n}-part qualified column reference (database-qualified names out of slice)"
        ))),
    }
}

/// Short AST tag for error messages (first token of the Debug form).
fn short_form(e: &impl std::fmt::Debug) -> String {
    let s = format!("{e:?}");
    s.split(['(', ' ', '{'])
        .next()
        .unwrap_or("expr")
        .to_string()
}
