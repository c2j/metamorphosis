//! `--engine lean` CLI regression tests (fourth review N2 / schema contract).
//!
//! The Lean engine is position-sensitive: column indices position into rows,
//! so the `--schema schema.json` path must preserve the JSON document's
//! column order exactly like the DDL path. These tests drive the real binary
//! over the three order-sensitive rules with both schema formats and require
//! `Equivalent` from each. They need the Lean toolchain (lake); CI installs
//! it (qed-verify.yml). Without lake they skip with an explicit message —
//! only this file is tolerant; the case-matrix suite still requires Lean.

use std::process::Command;

const ORDERS_USERS_JSON: &str = r#"{"orders": {"columns": {"id": "INTEGER", "user_id": "INTEGER NOT NULL", "amount": "INTEGER NOT NULL"}, "primary_key": ["id"]}, "users": {"columns": {"id": "INTEGER", "name": "VARCHAR(100)"}, "primary_key": ["id"]}}"#;
const ORDERS_USERS_DDL: &str = "CREATE TABLE orders (id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL, amount INTEGER NOT NULL); CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100));";

fn lake_available() -> bool {
    if std::env::var("SQLSEM_LAKE").is_ok() {
        return true;
    }
    if let Ok(path) = std::env::var("PATH") {
        if std::env::split_paths(&path).any(|d| d.join("lake").is_file()) {
            return true;
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home)
        .join(".elan/bin/lake")
        .is_file()
}

/// Run `verify --engine lean` with the given schema file; returns stdout.
fn run_verify(tmp: &std::path::Path, schema_name: &str, rule: &str) -> (String, i32) {
    let tmpdir = format!("{}", tmp.display());
    let output = Command::new(env!("CARGO_BIN_EXE_metamorphosis"))
        .args([
            "verify",
            &format!("{tmpdir}/orig_{rule}.sql"),
            &format!("{tmpdir}/rew_{rule}.sql"),
            "--engine",
            "lean",
            "--rule",
            rule,
            "--schema",
            &format!("{tmpdir}/{schema_name}"),
        ])
        .output()
        .expect("spawn metamorphosis binary");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

fn write_case_files(tmp: &std::path::Path, rule: &str, orig: &str, rew: &str) {
    std::fs::write(tmp.join(format!("orig_{rule}.sql")), orig).unwrap();
    std::fs::write(tmp.join(format!("rew_{rule}.sql")), rew).unwrap();
    std::fs::write(tmp.join("schema.json"), ORDERS_USERS_JSON).unwrap();
    std::fs::write(tmp.join("schema.sql"), ORDERS_USERS_DDL).unwrap();
}

fn assert_equivalent_via_both_formats(rule: &str, orig: &str, rew: &str) {
    if !lake_available() {
        eprintln!("SKIP: lake not found — install elan to run CLI lean tests");
        return;
    }
    let tmp = tempfile::Builder::new()
        .prefix("lean_cli_schema")
        .tempdir()
        .unwrap();
    write_case_files(tmp.path(), rule, orig, rew);
    for schema_name in ["schema.json", "schema.sql"] {
        let (stdout, code) = run_verify(tmp.path(), schema_name, rule);
        assert!(
            stdout.contains("Equivalent") && code == 0,
            "rule {rule} via {schema_name}: expected Equivalent/exit 0, got exit {code}: {stdout}"
        );
    }
}

#[test]
fn in_to_join_equivalent_via_json_and_ddl_schema() {
    assert_equivalent_via_both_formats(
        "in-to-join",
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
    );
}

#[test]
fn eliminate_select_star_equivalent_via_json_and_ddl_schema() {
    assert_equivalent_via_both_formats(
        "eliminate-select-star",
        "SELECT * FROM orders WHERE id = 1",
        "SELECT id, user_id, amount FROM orders WHERE id = 1",
    );
}

#[test]
fn not_in_to_anti_join_equivalent_via_json_and_ddl_schema() {
    assert_equivalent_via_both_formats(
        "not-in-to-anti-join",
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.id IS NULL",
    );
}

/// A single-column `primary_key` naming a column that does not exist was
/// silently dropped (quietly weakening the schema); it must fail loudly
/// instead (fifth review §二.4). This error path exits before any lake
/// invocation, so the test runs without a Lean toolchain.
#[test]
fn pk_naming_missing_column_fails_loudly() {
    let tmp = tempfile::Builder::new()
        .prefix("lean_cli_bogus_pk")
        .tempdir()
        .unwrap();
    let dir = tmp.path().to_string_lossy().into_owned();
    std::fs::write(tmp.path().join("orig_nvl.sql"), "SELECT id FROM users").unwrap();
    std::fs::write(tmp.path().join("rew_nvl.sql"), "SELECT id FROM users").unwrap();
    std::fs::write(
        tmp.path().join("bogus_pk.json"),
        r#"{"users": {"columns": {"id": "INTEGER", "name": "VARCHAR(100)"}, "primary_key": ["email"]}}"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_metamorphosis"))
        .args([
            "verify",
            &format!("{dir}/orig_nvl.sql"),
            &format!("{dir}/rew_nvl.sql"),
            "--engine",
            "lean",
            "--rule",
            "nvl-to-case",
            "--schema",
            &format!("{dir}/bogus_pk.json"),
        ])
        .output()
        .expect("spawn metamorphosis binary");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains("primary_key column 'email' not found"),
        "expected an explicit missing-pk-column error, got: {stderr}"
    );
}
