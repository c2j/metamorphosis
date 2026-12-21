//! Lean toolchain runner: writes the generated module into the `sqlsem`
//! project, builds the library once, then type-checks the module with
//! `lake env lean`.
//!
//! Verdict contract (mirrors the QED/VeriEQL engines' honesty discipline):
//! * `Proven` — the kernel accepted the proof (exit 0, no `sorry` warning);
//! * `Unproven` — the theorem was emitted but rejected (`Unprovable` /
//!   premise missing); the stderr excerpt names the failing tactic;
//! * `Unsupported` / `NoProofStrategy` — refused before any Lean run.
//!
//! A `sorry` warning is treated as a failure, never as success.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::error::LeanError;
use crate::program::{emit_program, EmitOutcome, GeneratedProgram};
use crate::schema::LeanSchema;
use ogsql_parser::ast::Statement;

/// Verdict of a Lean-backed verification.
#[derive(Debug, Clone)]
pub enum LeanVerifyResult {
    /// Kernel-checked proof of the equivalence theorem.
    Proven { elapsed_ms: u128, artifact: PathBuf },
    /// The emitted theorem was rejected by Lean.
    Unproven { reason: String, artifact: PathBuf },
    /// Refused during lowering (outside the verified slice).
    Unsupported { reason: String },
    /// Lowered but no proof strategy for the rule.
    NoProofStrategy { reason: String },
    /// Toolchain / environment failure (missing lake, build failure).
    ToolchainError { message: String },
}

/// `--engine lean` verification entrypoint.
pub fn verify_with_lean(
    orig: &Statement,
    rew: &Statement,
    orig_sql: &str,
    rew_sql: &str,
    schema: &LeanSchema,
    rule_id: Option<&str>,
) -> LeanVerifyResult {
    let started = Instant::now();
    let outcome = emit_program(orig, rew, orig_sql, rew_sql, schema, rule_id);
    let program = match outcome {
        EmitOutcome::Program(p) => p,
        EmitOutcome::Unsupported { reason } => return LeanVerifyResult::Unsupported { reason },
        EmitOutcome::NoProofStrategy { reason } => {
            return LeanVerifyResult::NoProofStrategy { reason };
        }
    };

    let sqlsem = match sqlsem_dir() {
        Ok(d) => d,
        Err(e) => {
            return LeanVerifyResult::ToolchainError {
                message: e.to_string(),
            }
        }
    };

    // Build the sqlsem library (cached; cheap after the first run).
    if let Err(e) = run_lake(&sqlsem, &["build", "Sqlsem"], Duration::from_secs(1200)) {
        return LeanVerifyResult::ToolchainError {
            message: format!("lake build Sqlsem failed: {e}"),
        };
    }

    // Write the generated module under Generated/<hash>/.
    let artifact = sqlsem
        .join("Generated")
        .join(&program.artifact_stem)
        .join("Verify.lean");
    if let Err(e) = write_module(&sqlsem, &program) {
        return LeanVerifyResult::ToolchainError {
            message: format!("cannot write generated module: {e}"),
        };
    }

    // Type-check the generated module. Timeout is configurable for
    // high-load hosts where a single elaboration can exceed the default
    // (fifth review §二.3: load≈46 made one case time out at 300s; the same
    // case proved in 14.8s once load dropped). No retry — fail stays simple.
    let timeout_secs = std::env::var("SQLSEM_LEAN_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(300);
    let rel = artifact
        .strip_prefix(&sqlsem)
        .unwrap_or(&artifact)
        .to_path_buf();
    match run_lake_capture(
        &sqlsem,
        &["env", "lean"],
        Some(&rel),
        Duration::from_secs(timeout_secs),
    ) {
        // `output` is stdout+stderr combined: Lean reports a `sorry` as a
        // stdout warning with exit 0, so a stderr-only check never fired.
        Ok((0, output)) if !output.contains("sorry") => LeanVerifyResult::Proven {
            elapsed_ms: started.elapsed().as_millis(),
            artifact,
        },
        Ok((code, output)) => {
            let reason = if output.contains("sorry") {
                "declaration uses 'sorry' — treated as failure".to_string()
            } else {
                excerpt(&output)
            };
            LeanVerifyResult::Unproven {
                reason: format!("exit {code}: {reason}"),
                artifact,
            }
        }
        Err(e) => LeanVerifyResult::ToolchainError {
            message: format!("lake env lean failed: {e}"),
        },
    }
}

fn write_module(sqlsem: &Path, program: &GeneratedProgram) -> std::io::Result<PathBuf> {
    let dir = sqlsem.join("Generated").join(&program.artifact_stem);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("Verify.lean");
    std::fs::write(&path, &program.source)?;
    Ok(path)
}

/// Locate the sqlsem Lean project: `$SQLSEM_DIR`, else the crate-relative
/// `sqlsem/` directory (works in the repository checkout).
pub fn sqlsem_dir() -> Result<PathBuf, LeanError> {
    if let Ok(dir) = std::env::var("SQLSEM_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return Ok(p);
        }
        return Err(LeanError::SqlsemDir(p));
    }
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sqlsem");
    if p.is_dir() {
        return Ok(p);
    }
    Err(LeanError::SqlsemDir(p))
}

/// Locate the `lake` executable: `$SQLSEM_LAKE`, `$PATH`, `~/.elan/bin`.
fn lake_bin() -> Result<PathBuf, LeanError> {
    if let Ok(p) = std::env::var("SQLSEM_LAKE") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("lake");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    let elan = dirs_home().join(".elan/bin/lake");
    if elan.is_file() {
        return Ok(elan);
    }
    Err(LeanError::Toolchain(
        "lake not found — install elan (https://leanprover.github.io/lean4) or set SQLSEM_LAKE"
            .to_string(),
    ))
}

fn dirs_home() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Run `lake` with a deadline; returns Err on timeout or spawn failure.
fn run_lake(cwd: &Path, args: &[&str], timeout: Duration) -> Result<(), String> {
    let (code, stderr) = run_lake_capture(cwd, args, None, timeout)?;
    if code == 0 {
        Ok(())
    } else {
        Err(excerpt(&stderr))
    }
}

/// Run `lake` capturing (exit code, stderr). `extra` is appended after `args`.
///
/// stderr is drained by a reader thread (compiler diagnostics are small);
/// on timeout the child is killed, which unblocks the reader.
fn run_lake_capture(
    cwd: &Path,
    args: &[&str],
    extra: Option<&Path>,
    timeout: Duration,
) -> Result<(i32, String), String> {
    use std::io::Read;
    use std::sync::mpsc;

    let lake = lake_bin().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&lake);
    cmd.args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(x) = extra {
        cmd.arg(x);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot spawn {}: {e}", lake.display()))?;

    // Reader threads keep the pipes from filling. BOTH streams are captured:
    // Lean writes its diagnostics (sorry warnings, proof errors) to *stdout*
    // while exiting 0 with an empty stderr, so a stderr-only capture made
    // the sorry guard dead code and left `Unproven` reasons empty (fourth
    // review N1).
    let mut stderr_pipe = child.stderr.take().expect("stderr piped");
    let stdout_pipe = child.stdout.take();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let out_reader = stdout_pipe.map(|mut pipe| {
        let (tx2, rx2) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            let _ = tx2.send(buf);
        });
        rx2
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "lake timed out after {}s: {} {:?}",
                        timeout.as_secs(),
                        lake.display(),
                        args
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("wait failed: {e}")),
        }
    };

    let stderr = rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    let _ = err_reader.join();
    let mut stdout = Vec::new();
    if let Some(rx2) = out_reader {
        stdout = rx2.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    }
    // Combined output: Lean diagnostics may land on either stream, so sorry
    // detection and the excerpt see both.
    let mut combined = String::from_utf8_lossy(&stderr).into_owned();
    combined.push('\n');
    combined.push_str(&String::from_utf8_lossy(&stdout));
    Ok((status.code().unwrap_or(1), combined))
}

fn excerpt(lake_output: &str) -> String {
    let plain = strip_ansi(lake_output);
    let lines: Vec<&str> = plain
        .lines()
        .filter(|l| {
            l.contains("error")
                || l.contains("failed")
                || l.contains("sorry")
                || l.contains("theorem")
        })
        .take(8)
        .collect();
    let joined = lines.join(" | ");
    if joined.is_empty() {
        // Parse errors and other diagnostics may not carry the keywords
        // above; fall back to the raw tail so the artifact still names the
        // failing tactic (an empty excerpt loses the diagnosis entirely).
        let tail: String = plain
            .chars()
            .rev()
            .take(400)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        tail.trim().to_string()
    } else {
        joined
    }
}

/// Remove ANSI escape sequences (Lean colorizes diagnostics; the codes would
/// pollute the recorded excerpt).
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for e in chars.by_ref() {
                if e.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
