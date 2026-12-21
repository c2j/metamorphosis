//! ogsql2lean — emit Lean 4 equivalence theorems for SQL rewrite pairs.
//!
//! Third verification engine for metamorphosis (alongside QED/VeriEQL), per
//! the umbrella-repo file `docs/lean-sql-equivalence-research.md` §6/§10
//! (lives in GaussDB_Heptadecagon, not in this repository): lowers an
//! `ogsql-parser` `Statement::Select` pair to a thin set-semantics relation
//! IR, emits a generated Lean module against the hand-written `sqlsem`
//! semantic library (pinned Mathlib), and type-checks it with `lake env lean`.
//!
//! Zero Z3 dependency: pure string emission + kernel-checked proofs.
//!
//! Verdict honesty: a theorem is never emitted with `sorry`/`axiom`; refusals
//! are reported as `Unsupported` (feature outside the SPJ slice) or
//! `NoProofStrategy` (no per-rule tactic template yet).

pub mod error;
pub mod ir;
pub mod lower;
pub mod program;
pub mod runner;
pub mod schema;

pub use error::{LeanError, LeanResult};
pub use ir::{LDom, LExpr, LPred, LRel};
pub use program::{emit_program, EmitOutcome, GeneratedProgram};
pub use runner::{verify_with_lean, LeanVerifyResult};
pub use schema::{extract_schema, LeanColumn, LeanSchema, LeanTable};

/// Rule ids that currently have a kernel-checked proof strategy.
pub const PROVABLE_RULES: &[&str] = &[
    "nvl-to-case",
    "between-to-eq",
    "eliminate-select-star",
    "or-to-union-all",
    "union-to-union-all",
    "in-to-join",
    "not-in-to-anti-join",
    "concat-align",
    "mod-zero-guard",
    "nvl-to-coalesce",
    "decode-to-case",
];
