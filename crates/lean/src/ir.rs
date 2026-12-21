//! Target IR mirroring the `sqlsem` Lean model, plus plain-text Lean emission.
//!
//! The emitter is a *string emitter* on purpose (research report §10 step 2:
//! "纯字符串发射，先不追求 pretty printer 质量") — no pretty-printer
//! infrastructure, no Z3 dependency.

/// Non-null scalar value domain (`Sqlsem.Dom`).
#[derive(Debug, Clone, PartialEq)]
pub enum LDom {
    Int(i64),
    Str(String),
    Bool(bool),
}

/// Value expression (`Sqlsem.VExpr`).
#[derive(Debug, Clone, PartialEq)]
pub enum LExpr {
    /// 0-based column index.
    Col(usize),
    Lit(LDom),
    NullLit,
    Add(Box<LExpr>, Box<LExpr>),
    Sub(Box<LExpr>, Box<LExpr>),
    Mul(Box<LExpr>, Box<LExpr>),
    Mod(Box<LExpr>, Box<LExpr>),
    Concat(Box<LExpr>, Box<LExpr>),
    /// `NVL(a, b)`.
    Nvl(Box<LExpr>, Box<LExpr>),
    /// `CASE WHEN a IS NULL THEN t ELSE f END`. The NVL output shape has
    /// `f == a`; the emitter also translates shapes with `f ≠ a` (e.g. a
    /// *wrong* rewrite) — the proof strategy then refuses to prove them.
    CaseWhen(Box<LExpr>, Box<LExpr>, Box<LExpr>),
    /// A-mode (openGauss/Oracle) `a || b`: NULL treated as the empty string.
    ConcatA(Box<LExpr>, Box<LExpr>),
    /// DuckDB `concat(a, b)`: NULL treated as the empty string (documented
    /// axiom from spinduck probes).
    ConcatDd(Box<LExpr>, Box<LExpr>),
    /// A-mode `MOD(a, 0)` — the zero-divisor guard shape.
    ModA(Box<LExpr>, Box<LExpr>),
    /// `CASE WHEN s = w THEN t ELSE f END` — the eq-CASE chain that both
    /// DECODE and simple CASE lower to (NULL patterns refused for DECODE).
    CaseEq(Box<LExpr>, Box<LExpr>, Box<LExpr>, Box<LExpr>),
}

/// Predicate (`Sqlsem.Pred`).
#[derive(Debug, Clone, PartialEq)]
pub enum LPred {
    Eq(LExpr, LExpr),
    Lt(LExpr, LExpr),
    Le(LExpr, LExpr),
    Gt(LExpr, LExpr),
    Ge(LExpr, LExpr),
    And(Box<LPred>, Box<LPred>),
    Or(Box<LPred>, Box<LPred>),
    Not(Box<LPred>),
    IsNull(LExpr),
    Between(LExpr, LExpr, LExpr),
}

/// Relation expression (`Sqlsem` operators). `Table` references the
/// generated `Env` structure by field name.
#[derive(Debug, Clone, PartialEq)]
pub enum LRel {
    Table {
        field: String,
    },
    Filter {
        pred: LPred,
        input: Box<LRel>,
    },
    Project {
        targets: Vec<LExpr>,
        input: Box<LRel>,
    },
    ProjectStar {
        input: Box<LRel>,
    },
    Join {
        cond: LPred,
        left: Box<LRel>,
        right: Box<LRel>,
    },
    Union {
        left: Box<LRel>,
        right: Box<LRel>,
    },
    /// `WHERE x IN (SELECT y FROM t)` — keep rows of `a` with a non-null
    /// key equal to some (non-null) key of `b` (3VL discipline).
    FilterIn {
        ka: usize,
        kb: usize,
        input: Box<LRel>,
        other: Box<LRel>,
    },
    /// `WHERE x NOT IN (SELECT y FROM t)` — SQL 3VL: any NULL key in `b`
    /// makes every row unknown (empty result); NULL outer keys drop.
    FilterNotIn {
        ka: usize,
        kb: usize,
        input: Box<LRel>,
        other: Box<LRel>,
    },
    /// `a LEFT JOIN b ON c` — matched concatenations unioned with
    /// null-extended unmatched rows.
    LeftJoin {
        cond: LPred,
        left: Box<LRel>,
        right: Box<LRel>,
    },
}

/// Escape a Rust string for a Lean string literal.
///
/// Lean module sources are UTF-8, so printable non-ASCII characters (中文,
/// emoji, …) are emitted verbatim and stay lossless — the original `\xNN`
/// byte escape truncated multi-byte code points to their low byte, silently
/// rewriting the string the theorem was stated over. Only `"`, `\`, and
/// control characters are escaped. Control characters use Lean's `\xHH`
/// form: Lean 4 accepts `\xHH` and the four-digit `\uHHHH` but *not* the
/// braced `\u{…}` (that form is a compile error — `invalid hexadecimal
/// numeral`); every `char::is_control` (Cc) code point is ≤ 0xFF, so two
/// hex digits are sufficient.
pub fn lean_escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

impl LDom {
    /// Emit as a Lean `Dom` constructor application.
    pub fn emit(&self) -> String {
        match self {
            LDom::Int(i) => format!("(Dom.int {i})"),
            LDom::Str(s) => format!("(Dom.str \"{}\")", lean_escape_str(s)),
            LDom::Bool(b) => format!("(Dom.bool {b})"),
        }
    }
}

impl LExpr {
    /// Emit as a Lean `VExpr` term (fully qualified constructors).
    pub fn emit(&self) -> String {
        match self {
            LExpr::Col(i) => format!("(VExpr.col {i})"),
            LExpr::Lit(d) => format!("(VExpr.lit {})", d.emit()),
            LExpr::NullLit => "(VExpr.nullLit)".to_string(),
            LExpr::Add(a, b) => format!("(VExpr.add {} {})", a.emit(), b.emit()),
            LExpr::Sub(a, b) => format!("(VExpr.sub {} {})", a.emit(), b.emit()),
            LExpr::Mul(a, b) => format!("(VExpr.mul {} {})", a.emit(), b.emit()),
            LExpr::Mod(a, b) => format!("(VExpr.mod {} {})", a.emit(), b.emit()),
            LExpr::Concat(a, b) => format!("(VExpr.concat {} {})", a.emit(), b.emit()),
            LExpr::Nvl(a, b) => format!("(VExpr.nvl {} {})", a.emit(), b.emit()),
            LExpr::CaseWhen(a, t, f) => {
                format!("(VExpr.caseWhen {} {} {})", a.emit(), t.emit(), f.emit())
            }
            LExpr::ConcatA(a, b) => {
                format!("(VExpr.concatA {} {})", a.emit(), b.emit())
            }
            LExpr::ConcatDd(a, b) => {
                format!("(VExpr.concatDd {} {})", a.emit(), b.emit())
            }
            LExpr::ModA(a, b) => {
                format!("(VExpr.modA {} {})", a.emit(), b.emit())
            }
            LExpr::CaseEq(s2, w, t, f) => {
                format!(
                    "(VExpr.caseEq {} {} {} {})",
                    s2.emit(),
                    w.emit(),
                    t.emit(),
                    f.emit()
                )
            }
        }
    }
}

impl LPred {
    /// Emit as a Lean `Pred` term.
    pub fn emit(&self) -> String {
        match self {
            LPred::Eq(a, b) => format!("(Pred.eq {} {})", a.emit(), b.emit()),
            LPred::Lt(a, b) => format!("(Pred.lt {} {})", a.emit(), b.emit()),
            LPred::Le(a, b) => format!("(Pred.le {} {})", a.emit(), b.emit()),
            LPred::Gt(a, b) => format!("(Pred.gt {} {})", a.emit(), b.emit()),
            LPred::Ge(a, b) => format!("(Pred.ge {} {})", a.emit(), b.emit()),
            LPred::And(a, b) => format!("(Pred.and {} {})", a.emit(), b.emit()),
            LPred::Or(a, b) => format!("(Pred.or {} {})", a.emit(), b.emit()),
            LPred::Not(a) => format!("(Pred.not {})", a.emit()),
            LPred::IsNull(a) => format!("(Pred.isNull {})", a.emit()),
            LPred::Between(e, lo, hi) => {
                format!("(Pred.between {} {} {})", e.emit(), lo.emit(), hi.emit())
            }
        }
    }
}

impl LRel {
    /// Emit as a Lean `TypedRelation` term over `db.<field>`.
    pub fn emit(&self) -> String {
        match self {
            LRel::Table { field } => format!("db.{field}"),
            LRel::Filter { pred, input } => {
                format!("(Filter {} {})", pred.emit(), input.emit())
            }
            LRel::Project { targets, input } => {
                format!("(Project {} {})", emit_targets(targets), input.emit())
            }
            LRel::ProjectStar { input } => format!("(ProjectStar {})", input.emit()),
            LRel::Join { cond, left, right } => {
                format!("(Join {} {} {})", cond.emit(), left.emit(), right.emit())
            }
            LRel::Union { left, right } => {
                format!("(Union {} {})", left.emit(), right.emit())
            }
            LRel::FilterIn {
                ka,
                kb,
                input,
                other,
            } => {
                format!("(FilterIn {} {} {} {})", ka, kb, input.emit(), other.emit())
            }
            LRel::FilterNotIn {
                ka,
                kb,
                input,
                other,
            } => {
                format!(
                    "(FilterNotIn {} {} {} {})",
                    ka,
                    kb,
                    input.emit(),
                    other.emit()
                )
            }
            LRel::LeftJoin { cond, left, right } => {
                format!(
                    "(LeftJoin {} {} {})",
                    cond.emit(),
                    left.emit(),
                    right.emit()
                )
            }
        }
    }
}

/// Whether `ts` is the identity list `col 0 .. col (len-1)` — the shape
/// emitted in the compact `List.map VExpr.col (List.range n)` form (the form
/// the sqlsem rewrite lemmas are stated in; see [`emit_targets`]).
fn is_full_range(ts: &[LExpr]) -> bool {
    !ts.is_empty() && ts.iter().enumerate().all(|(i, t)| t == &LExpr::Col(i))
}

/// Emit a projection target list exactly as [`LRel::emit`] renders a
/// `Project` node's targets: identity lists go out in the compact
/// `List.map VExpr.col (List.range n)` form (what `join_project_filterin`,
/// `filternotin_leftjoin_isnull` and `pointwise_cols_id_range` hard-code),
/// everything else as an explicit list. Proof tactics that spell a target
/// list MUST route through this helper — a tactic whose list spelling differs
/// syntactically from the goal makes `rw` fail with "pattern not found" even
/// though the two forms are definitionally equal.
pub fn emit_targets(ts: &[LExpr]) -> String {
    if is_full_range(ts) {
        return format!("(List.map VExpr.col (List.range {}))", ts.len());
    }
    format!(
        "[{}]",
        ts.iter().map(|t| t.emit()).collect::<Vec<_>>().join(", ")
    )
}
