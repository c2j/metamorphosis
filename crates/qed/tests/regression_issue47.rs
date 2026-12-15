//! Regression tests for GitHub issue #47:
//! String/Float literals were encoded as a fresh Z3 constant per occurrence,
//! so the same literal on both sides of an equivalence check could take
//! different values — producing false `NotEquivalent` results (e.g. for
//! `BETWEEN` expansions containing string literals).

use std::path::PathBuf;

use metamorphosis_qed::prover::{ProofResult, ProverConfig};
use metamorphosis_qed::schema::extract_rich_schema;
use metamorphosis_qed::verify::verify_rewrite;
use ogsql_parser::ast::Statement;
use ogsql_parser::Parser;

fn parse_ddl(sql: &str) -> Vec<Statement> {
    let (stmts, _) = Parser::parse_sql(sql);
    stmts.into_iter().map(|si| si.statement).collect()
}

fn parse_single(sql: &str) -> Statement {
    let (stmts, _) = Parser::parse_sql(sql);
    stmts
        .into_iter()
        .next()
        .expect("expected one statement")
        .statement
}

fn prover_config() -> ProverConfig {
    ProverConfig {
        binary_path: PathBuf::from("qed-prover"),
        timeout_secs: 120,
        workdir: None,
    }
}

/// `x BETWEEN lo AND hi AND status <> 'lit'` must be Equivalent to its
/// expanded form `x >= lo AND x <= hi AND status <> 'lit'`. String literals
/// must intern by value so both sides share the same Z3 constant.
#[test]
fn should_prove_equivalent_for_between_with_string_literal() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20))");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single(
        "SELECT id FROM orders WHERE id BETWEEN 100 AND 100 AND status <> 'CANCELLED'",
    );
    let rewritten = parse_single("SELECT id FROM orders WHERE id = 100 AND status <> 'CANCELLED'");

    let result = verify_rewrite(
        "issue-47-between-string",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent for BETWEEN vs = with string literal, got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// The same string literal appearing twice in one query must denote the same
/// value: `status = 'X' OR status <> 'X'` style tautologies rely on it.
#[test]
fn should_intern_repeated_string_literal_within_one_query() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20))");
    let schema = extract_rich_schema(&ddl);

    let original =
        parse_single("SELECT id FROM orders WHERE status = 'ACTIVE' OR status <> 'ACTIVE'");
    let rewritten = parse_single("SELECT id FROM orders");

    let result = verify_rewrite(
        "issue-47-repeated-literal",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent for tautological string literal predicate, got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// Float literals must also intern by value: `a BETWEEN 1.5 AND 1.5` is
/// equivalent to `a = 1.5`.
#[test]
fn should_prove_equivalent_for_between_with_float_literal() {
    let ddl = parse_ddl("CREATE TABLE t (a FLOAT)");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single("SELECT a FROM t WHERE a BETWEEN 1.5 AND 1.5");
    let rewritten = parse_single("SELECT a FROM t WHERE a = 1.5");

    let result = verify_rewrite(
        "issue-47-between-float",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent for BETWEEN vs = with float literal, got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}
