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
///
/// NOTE: QED encodes every column as a non-null Int sort and does not model
/// SQL three-valued logic — `status` is declared NOT NULL so the tautology
/// `x = c OR x <> c` holds in the encoded theory.
#[test]
fn should_intern_repeated_string_literal_within_one_query() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20) NOT NULL)");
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

/// Different string literals are different values: `'A'` and `'B'` must be
/// pairwise distinct constants, otherwise the solver can equate them and
/// build a false counterexample for `s = 'A' AND s <> 'B'` vs `s = 'A'`.
#[test]
fn should_treat_different_string_literals_as_distinct_values() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20) NOT NULL)");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single("SELECT id FROM orders WHERE status = 'A' AND status <> 'B'");
    let rewritten = parse_single("SELECT id FROM orders WHERE status = 'A'");

    let result = verify_rewrite(
        "issue-47-distinct-literals",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent (s='A' AND s<>'B' implies s='A' when 'A'!='B'), got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// Guard: genuinely different literals must remain distinguishable.
#[test]
fn should_keep_different_string_literals_not_equivalent() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20) NOT NULL)");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single("SELECT id FROM orders WHERE status = 'A'");
    let rewritten = parse_single("SELECT id FROM orders WHERE status = 'B'");

    let result = verify_rewrite(
        "issue-47-literals-differ",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::NotEquivalent { .. }),
            "Expected NotEquivalent for 'A' vs 'B', got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// Float literals get the same distinct-value treatment as strings.
#[test]
fn should_treat_different_float_literals_as_distinct_values() {
    let ddl = parse_ddl("CREATE TABLE t (a FLOAT)");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single("SELECT a FROM t WHERE a = 1.5 AND a <> 2.5");
    let rewritten = parse_single("SELECT a FROM t WHERE a = 1.5");

    let result = verify_rewrite(
        "issue-47-distinct-floats",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent (a=1.5 AND a<>2.5 implies a=1.5 when 1.5!=2.5), got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// Uninterpreted function calls must encode deterministically: the same
/// function applied to the same argument must yield the same Z3 symbol on
/// both sides, so `f(x) = f(x)` is a tautology (was a false NotEquivalent
/// when each occurrence got a fresh constant).
#[test]
fn should_encode_uninterpreted_function_deterministically() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20) NOT NULL)");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single("SELECT id FROM orders WHERE myfunc(id) = myfunc(id)");
    let rewritten = parse_single("SELECT id FROM orders");

    let result = verify_rewrite(
        "issue-47-function-deterministic",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent for f(x)=f(x) tautology, got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// The same uninterpreted function applied to *different* arguments must get
/// different symbols: `f(a) = f(b)` is not a tautology.
#[test]
fn should_distinguish_function_calls_with_different_args() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, amount INTEGER)");
    let schema = extract_rich_schema(&ddl);

    let original = parse_single("SELECT id FROM orders WHERE myfunc(id) = myfunc(amount)");
    let rewritten = parse_single("SELECT id FROM orders WHERE myfunc(id) = myfunc(id)");

    let result = verify_rewrite(
        "issue-47-function-args",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::NotEquivalent { .. }),
            "Expected NotEquivalent for f(id)=f(amount) vs f(id)=f(id), got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}

/// Unsupported binary operators (e.g. LIKE) must encode deterministically:
/// the same predicate on both sides of a commuted AND must share one symbol.
#[test]
fn should_encode_unknown_binary_op_deterministically() {
    let ddl = parse_ddl("CREATE TABLE orders (id INTEGER, status VARCHAR(20) NOT NULL)");
    let schema = extract_rich_schema(&ddl);

    // NOTE: parenthesized — ogsql-parser binds LIKE looser than AND, so
    // unparenthesized `x LIKE 'p' AND y` parses as `x LIKE ('p' AND y)`.
    let original = parse_single("SELECT id FROM orders WHERE (status LIKE 'A%') AND (id > 0)");
    let rewritten = parse_single("SELECT id FROM orders WHERE (id > 0) AND (status LIKE 'A%')");

    let result = verify_rewrite(
        "issue-47-unknown-op-deterministic",
        &original,
        &rewritten,
        &schema,
        &prover_config(),
    );

    match result {
        Ok(vr) => assert!(
            matches!(vr.proof, ProofResult::Equivalent),
            "Expected Equivalent for commuted LIKE predicate, got: {:?}",
            vr.proof
        ),
        Err(e) => panic!("Prover failed: {e}"),
    }
}
