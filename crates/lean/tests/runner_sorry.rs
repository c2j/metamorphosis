//! N1 (fourth review): the `sorry` guard must inspect COMBINED output.
//!
//! `lake env lean` reports a `sorry` as a **stdout** warning while exiting 0
//! with an empty stderr; proof errors land on stdout too. A stderr-only
//! capture made the "sorry is treated as failure" guarantee dead code and
//! left `Unproven` reasons empty. This test drives `verify_with_lean`
//! against a fake `lake` (via `SQLSEM_LAKE`) that emits the sorry warning on
//! stdout and exits 0 — the verdict must be `Unproven` with a non-empty
//! reason, never `Proven`.

use metamorphosis_lean::LeanVerifyResult;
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
    out.statements.into_iter().next().unwrap().statement
}

fn schema_ddl() -> metamorphosis_lean::LeanSchema {
    let ddl = "CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100), email VARCHAR(200));";
    let (infos, errors) = Parser::parse_sql(ddl);
    assert!(errors.is_empty(), "schema parse errors: {errors:?}");
    let stmts: Vec<_> = infos.into_iter().map(|si| si.statement).collect();
    metamorphosis_lean::extract_schema(&stmts)
}

#[test]
fn sorry_warning_on_stdout_must_fail_verification() {
    let tmp = tempfile::Builder::new()
        .prefix("fake_lake")
        .tempdir()
        .unwrap();
    let lake = tmp.path().join("lake");
    std::fs::write(
        &lake,
        "#!/bin/sh\n\
         if [ \"$1\" = \"env\" ]; then\n\
         \x20 echo \"warning: declaration uses 'sorry'\"\n\
         fi\n\
         exit 0\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&lake, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Own test binary => process-global env cannot race other harnesses.
    std::env::set_var("SQLSEM_LAKE", &lake);

    let orig = "SELECT id, NVL(name, 'x') FROM users";
    let rew = "SELECT id, CASE WHEN name IS NULL THEN 'x' ELSE name END FROM users";
    let result = metamorphosis_lean::verify_with_lean(
        &parse_one(orig),
        &parse_one(rew),
        orig,
        rew,
        &schema_ddl(),
        Some("nvl-to-case"),
    );

    match &result {
        LeanVerifyResult::Unproven { reason, .. } => {
            assert!(
                reason.contains("sorry"),
                "Unproven reason must name the sorry, got: {reason}"
            );
        }
        other => panic!("sorry-on-stdout must be treated as failure, got: {other:?}"),
    }
}
