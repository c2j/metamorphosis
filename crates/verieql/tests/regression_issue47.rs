//! Regression test for GitHub issue #47 (VeriEQL side):
//! `Expr::SqlNull` was encoded as `Int::fresh_const("SQL_NULL")`, creating a
//! new unconstrained Z3 variable per occurrence. Identical queries containing
//! NULL literals therefore encoded differently and were falsely reported
//! `NotEquivalent`.

use metamorphosis_verieql::types::*;
use metamorphosis_verieql::VeriEql;

fn emp_schema() -> Vec<TableSchema> {
    vec![TableSchema {
        name: "EMP".into(),
        columns: vec![
            ColumnDef {
                name: "ID".into(),
                col_type: ColumnType::Integer,
            },
            ColumnDef {
                name: "SAL".into(),
                col_type: ColumnType::Integer,
            },
        ],
    }]
}

/// Identity proof over a NULL literal must be Equivalent: SQL_NULL must be a
/// single shared constant, not a per-occurrence fresh variable.
#[test]
fn should_encode_sql_null_as_shared_constant() {
    let result = VeriEql::verify(
        "SELECT ID FROM EMP WHERE SAL = NULL",
        "SELECT ID FROM EMP WHERE SAL = NULL",
        &emp_schema(),
        &serde_json::json!(null),
        Bound(2),
        Semantics::Bag,
    );

    match result {
        Ok(report) => assert!(
            matches!(report.result, ProofResult::Equivalent),
            "Identity proof with NULL literal should be Equivalent. Got: {:?}",
            report.result
        ),
        Err(e) => panic!("NULL literal identity should not error: {e}"),
    }
}
