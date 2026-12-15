//! QED-based offline verification for Metamorphosis rewrite rules.
//!
//! Provides tools to verify that SQL rewrites produced by Metamorphosis
//! rules are semantically equivalent to the original queries, using the
//! QED prover (<https://github.com/qed-solver/prover>).
//!
//! # Architecture
//!
//! 1. [`schema`] — Extract rich schema (PK, FK, NOT NULL, CHECK) from DDL
//! 2. [`ir`] — QED intermediate representation types (Rust → JSON)
//! 3. [`translator`] — ogsql-parser AST → QED Relation translator
//! 4. [`prover`] — QED prover binary harness
//! 5. [`verify`] — End-to-end verification pipeline
//!
//! # Modeling boundaries (proof strength)
//!
//! The embedded Z3 encoding ([`z3_solver`]) is a *syntactic* encoding, not a
//! full SQL semantics model. Trust `Equivalent`/`NotEquivalent` results as
//! follows:
//!
//! - **Literals**: `String`/`Float` literals are interned by exact value
//!   (hex-encoded symbol names) and asserted pairwise distinct within one
//!   verification run across the two compared queries. `Int`/`Bool` literals
//!   are exact. Distinctness is *not* asserted across types (e.g. `'1'` vs
//!   `1.0`) and does not carry over between separate `verify` invocations.
//! - **Functions & unknown operators**: `QedExpr::Function` and unsupported
//!   binary ops encode as uninterpreted constants keyed by their structural
//!   payload. Identical calls share one symbol; different calls get
//!   different symbols. Function *semantics* (e.g. `UPPER` vs `LOWER`
//!   relationships) are **not** modeled — equivalences that depend on them
//!   may return `Unknown`/`NotEquivalent` and should be reviewed manually.
//! - **NULL / three-valued logic**: only a single `SQL_NULL` constant is
//!   modeled; SQL three-valued logic (`NULL` comparisons, `NOT IN` with
//!   nullable columns, etc.) is **not** faithfully encoded. Results
//!   involving nullable columns should be treated as advisory and checked
//!   manually or against real data.
//!
//! When a rewrite touches any of the above, prefer `--fail-on-inconclusive`
//! and human review over trusting an `Equivalent` verdict blindly.

pub mod ir;
pub mod prover;
pub mod prover_compat;
pub mod schema;
pub mod translator;
pub mod verify;
pub mod z3_solver;

pub use ir::{QedAggArg, QedAggCall, QedExpr, QedInput, QedRelation, QedSchema, QedValue};

pub use prover::{ProofResult, ProverConfig, ProverError};
pub use prover_compat::{
    convert_expr, convert_input, convert_relation, map_data_type, ProverAggCall, ProverDataType,
    ProverExpr, ProverInput, ProverJoinKind, ProverRelation, ProverSchema, VL,
};

pub use schema::{
    CheckConstraint, ColumnInfo, ForeignKeyInfo, ReferentialAction, RichSchema, TableConstraints,
    TableInfo,
};

pub use translator::{AstTranslator, TranslateError};

pub use verify::{VerificationResult, VerifyError};
