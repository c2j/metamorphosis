//! Error types for the Lean emitter and runner.

use std::path::PathBuf;

/// Failure modes of `ogsql2lean`.
///
/// `Unsupported` carries a machine-readable reason; it is a *refusal* (the
/// statement is outside the verified SPJ slice), not a bug. `LowerError`
/// means the statement is in the slice's grammar but the emitter could not
/// resolve a name against the schema — also reported honestly, never guessed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LeanError {
    /// The statement uses a feature outside the verified slice.
    #[error("unsupported feature: {reason}")]
    Unsupported { reason: String },

    /// A name (table/column/alias) could not be resolved against the schema.
    #[error("unresolved name: {reason}")]
    Unresolved { reason: String },

    /// The rule has no emitted proof strategy (theorem is stated but not
    /// provable with the current lemma library).
    #[error("no proof strategy for rule '{0}'")]
    NoProofStrategy(String),

    /// `lake`/`lean` invocation failed (missing toolchain, build error,
    /// theorem rejected by the kernel).
    #[error("lean toolchain error: {0}")]
    Toolchain(String),

    /// The sqlsem project directory is missing or misconfigured.
    #[error("sqlsem project not found at {0}")]
    SqlsemDir(PathBuf),

    /// IO failure while writing generated modules.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Shorthand result type for the emitter.
pub type LeanResult<T> = Result<T, LeanError>;

/// Convenience constructor for [`LeanError::Unsupported`].
pub fn unsupported(reason: impl Into<String>) -> LeanError {
    LeanError::Unsupported {
        reason: reason.into(),
    }
}
