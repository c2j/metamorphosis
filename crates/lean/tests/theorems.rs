//! End-to-end tests for the provable rewrite rules (emission shape + kernel).
//!
//! The emission-shape tests run everywhere (no Lean toolchain needed). The
//! final test runs the full pipeline (`lake build` + `lake env lean`) when a
//! Lean toolchain is available and otherwise returns early with an explicit
//! SKIP message — note this only makes THIS test tolerant of a missing
//! toolchain: the case-matrix test (and `cargo test --workspace`) still
//! require Lean, which CI installs (qed-verify.yml: elan + Mathlib cache).
//! Without Lean, `cargo test -p metamorphosis-lean --test theorems` alone
//! passes; the full crate suite does not.

use metamorphosis_lean::{emit_program, extract_schema, EmitOutcome};
use ogsql_parser::{ParseOptions, Parser};

fn parse_one(sql: &str) -> ogsql_parser::ast::Statement {
    let out = Parser::parse_sql_with_options(
        sql,
        ParseOptions {
            preserve_comments: false,
            mybatis_params: false,
        },
    );
    assert!(out.errors.is_empty(), "parse errors: {:?}", out.errors);
    assert_eq!(out.statements.len(), 1, "expected exactly one statement");
    out.statements.into_iter().next().unwrap().statement
}

fn schema_ddl() -> metamorphosis_lean::LeanSchema {
    let ddl = "CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100), email VARCHAR(200));\
               CREATE TABLE products (id INTEGER PRIMARY KEY, price INTEGER, status VARCHAR(20));";
    let (infos, errors) = Parser::parse_sql(ddl);
    assert!(errors.is_empty());
    let stmts: Vec<_> = infos.into_iter().map(|si| si.statement).collect();
    extract_schema(&stmts)
}

fn emit_for(orig_sql: &str, rew_sql: &str, rule: &str) -> String {
    let orig = parse_one(orig_sql);
    let rew = parse_one(rew_sql);
    let schema = schema_ddl();
    match emit_program(&orig, &rew, orig_sql, rew_sql, &schema, Some(rule)) {
        EmitOutcome::Program(p) => p.source,
        other => panic!("expected Program, got {other:?}"),
    }
}

/// Helper mirroring `emit_for` for outcome-level assertions.
fn emit_outcome(orig_sql: &str, rew_sql: &str, rule: &str) -> EmitOutcome {
    let orig = parse_one(orig_sql);
    let rew = parse_one(rew_sql);
    let schema = schema_ddl();
    emit_program(&orig, &rew, orig_sql, rew_sql, &schema, Some(rule))
}

// ── nvl-to-case ──────────────────────────────────────────────────────────

#[test]
fn should_emit_nvl_to_case_theorem() {
    let src = emit_for(
        "SELECT id, NVL(name, 'unknown') FROM users",
        "SELECT id, CASE WHEN name IS NULL THEN 'unknown' ELSE name END FROM users",
        "nvl-to-case",
    );
    assert!(src.contains("theorem r_nvl_to_case_equiv"), "{src}");
    assert!(src.contains("VExpr.nvl"), "{src}");
    assert!(src.contains("VExpr.caseWhen"), "{src}");
    assert!(src.contains("eval_nvl_case"), "{src}");
    assert!(
        !src.lines().any(|l| l.trim() == "sorry"),
        "generated module must not contain a sorry tactic:\n{src}"
    );
}

#[test]
fn should_reject_nvl_pair_with_extra_where_change() {
    let outcome = emit_outcome(
        "SELECT id, NVL(name, 'x') FROM users WHERE id = 1",
        "SELECT id, CASE WHEN name IS NULL THEN 'x' ELSE name END FROM users WHERE id = 2",
        "nvl-to-case",
    );
    assert!(
        matches!(outcome, EmitOutcome::NoProofStrategy { .. }),
        "{outcome:?}"
    );
}

// ── between-to-eq ────────────────────────────────────────────────────────

#[test]
fn should_emit_between_to_eq_theorem_with_cell_int_premise() {
    let src = emit_for(
        "SELECT id, price FROM products WHERE price BETWEEN 100 AND 100",
        "SELECT id, price FROM products WHERE price = 100",
        "between-to-eq",
    );
    assert!(src.contains("theorem r_between_to_eq_equiv"), "{src}");
    assert!(src.contains("filter_between_eq"), "{src}");
    // Schema premise: price (index 1) is INTEGER → CellInt premise emitted.
    assert!(
        src.contains("CellInt (r.getD 1 none)"),
        "expected CellInt premise in:\n{src}"
    );
    assert!(src.contains("TableOK db.products 3"), "{src}");
    assert!(
        !src.lines().any(|l| l.trim() == "sorry"),
        "generated module must not contain a sorry tactic:\n{src}"
    );
}

#[test]
fn should_refuse_between_on_varchar_column() {
    let outcome = emit_outcome(
        "SELECT id, status FROM products WHERE status BETWEEN 'a' AND 'a'",
        "SELECT id, status FROM products WHERE status = 'a'",
        "between-to-eq",
    );
    assert!(
        matches!(outcome, EmitOutcome::NoProofStrategy { .. }),
        "{outcome:?}"
    );
}

// ── eliminate-select-star ────────────────────────────────────────────────

#[test]
fn should_emit_select_star_theorem() {
    let src = emit_for(
        "SELECT * FROM users WHERE id = 1",
        "SELECT id, name, email FROM users WHERE id = 1",
        "eliminate-select-star",
    );
    assert!(
        src.contains("theorem r_eliminate_select_star_equiv"),
        "{src}"
    );
    assert!(src.contains("ProjectStar"), "{src}");
    assert!(src.contains("List.map VExpr.col (List.range 3)"), "{src}");
    assert!(src.contains("project_cols_id"), "{src}");
    assert!(src.contains("TableOK db.users 3"), "{src}");
    assert!(
        !src.lines().any(|l| l.trim() == "sorry"),
        "generated module must not contain a sorry tactic:\n{src}"
    );
}

// ── Unsupported refusals are precise ─────────────────────────────────────

#[test]
fn should_refuse_order_by_with_named_reason() {
    let outcome = emit_outcome(
        "SELECT id FROM users ORDER BY id",
        "SELECT id FROM users ORDER BY id",
        "nvl-to-case",
    );
    match outcome {
        EmitOutcome::Unsupported { reason } => assert!(reason.contains("ORDER BY"), "{reason}"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn should_refuse_subquery_with_named_reason() {
    let outcome = emit_outcome(
        "SELECT id FROM users WHERE EXISTS (SELECT 1 FROM products)",
        "SELECT id FROM users LIMIT 1",
        "nvl-to-case",
    );
    assert!(
        matches!(outcome, EmitOutcome::Unsupported { .. }),
        "{outcome:?}"
    );
}

// ── Full pipeline (requires Lean toolchain) ──────────────────────────────

#[test]
fn should_prove_all_three_theorems_with_lake() {
    let lake = find_lake();
    let Some(_lake) = lake else {
        eprintln!("SKIP: lake not found — install elan to run the kernel-checked path");
        return;
    };

    let cases: &[(&str, &str, &str)] = &[
        (
            "nvl-to-case",
            "SELECT id, NVL(name, 'unknown') FROM users",
            "SELECT id, CASE WHEN name IS NULL THEN 'unknown' ELSE name END FROM users",
        ),
        (
            "between-to-eq",
            "SELECT id, price FROM products WHERE price BETWEEN 100 AND 100",
            "SELECT id, price FROM products WHERE price = 100",
        ),
        (
            "eliminate-select-star",
            "SELECT * FROM users WHERE id = 1",
            "SELECT id, name, email FROM users WHERE id = 1",
        ),
    ];

    let schema = schema_ddl();
    for (rule, orig_sql, rew_sql) in cases {
        let orig = parse_one(orig_sql);
        let rew = parse_one(rew_sql);
        let result = metamorphosis_lean::verify_with_lean(
            &orig,
            &rew,
            orig_sql,
            rew_sql,
            &schema,
            Some(rule),
        );
        match &result {
            metamorphosis_lean::LeanVerifyResult::Proven { .. } => {}
            other => panic!("rule {rule} did not prove: {other:?}\n(orig: {orig_sql})"),
        }
    }
}

fn find_lake() -> Option<std::path::PathBuf> {
    if metamorphosis_lean::runner::sqlsem_dir().is_err() {
        return None;
    }
    let path_var = std::env::var("PATH").ok().unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join("lake");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let home = std::env::var("HOME").ok()?;
    let elan = std::path::PathBuf::from(home).join(".elan/bin/lake");
    elan.is_file().then_some(elan)
}

// ── Unicode string literals are emitted losslessly ───────────────────────

/// Non-ASCII literals (中文 / emoji) must reach the Lean module verbatim —
/// the previous `\xNN` byte escape truncated multi-byte code points, so the
/// theorem was stated over silently rewritten strings.
#[test]
fn should_emit_unicode_string_literals_verbatim() {
    let src = emit_for(
        "SELECT id, NVL(name, '中文🎉') FROM users",
        "SELECT id, CASE WHEN name IS NULL THEN '中文🎉' ELSE name END FROM users",
        "nvl-to-case",
    );
    assert!(src.contains("中文🎉"), "raw literal lost:\n{src}");
    assert!(
        !src.contains("\\x"),
        "byte-truncated escape present:\n{src}"
    );
    assert!(src.contains("theorem r_nvl_to_case_equiv"), "{src}");
}

/// Control characters (e.g. ESC) must escape to Lean's `\xHH` form: the
/// braced `\u{…}` emitted by an earlier fix is not valid Lean 4 string
/// syntax (`invalid hexadecimal numeral`) and turned provable pairs into
/// Unproven. This asserts the emission AND the kernel verdict end-to-end.
#[test]
fn should_escape_control_chars_to_lean_xhh_and_kernel_prove() {
    let orig = "SELECT id, NVL(name, 'a\u{1b}b') FROM users";
    let rew = "SELECT id, CASE WHEN name IS NULL THEN 'a\u{1b}b' ELSE name END FROM users";
    let src = emit_for(orig, rew, "nvl-to-case");
    assert!(
        src.contains("\"a\\x1bb\""),
        "ESC not emitted as \\x1b:\n{src}"
    );
    assert!(
        !src.contains("\\u{"),
        "braced \\u{{…}} escape present:\n{src}"
    );

    // Kernel-level: the escaped module must type-check and prove.
    let orig_stmt = parse_one(orig);
    let rew_stmt = parse_one(rew);
    let result = metamorphosis_lean::verify_with_lean(
        &orig_stmt,
        &rew_stmt,
        orig,
        rew,
        &schema_ddl(),
        Some("nvl-to-case"),
    );
    match &result {
        metamorphosis_lean::LeanVerifyResult::Proven { .. } => {}
        other => panic!("control-char pair did not prove: {other:?}"),
    }
}
