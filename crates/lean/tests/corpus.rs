//! Emission success-rate over the `tests/regress/cases` corpus
//! (Go/No-Go criterion (b): ≥ 90% on the SPJ subset).
//!
//! The SPJ subset is classified by *text markers* independent of the emitter
//! (subqueries, aggregation, ordering, joins → excluded), so the metric does
//! not re-use the emitter's own refusals as its denominator. Emission = both
//! ASTs lowered to the Lean IR and the module text generated; a missing proof
//! strategy (`NoProofStrategy`) still counts as an emission — criterion (b)
//! measures the emitter, not the prover.

use std::path::{Path, PathBuf};

use metamorphosis_lean::{emit_program, extract_schema, EmitOutcome};
use ogsql_parser::{ParseOptions, Parser};

fn parse_file(path: &Path) -> Vec<ogsql_parser::ast::Statement> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let sql = String::from_utf8_lossy(&bytes);
    let out = Parser::parse_sql_with_options(
        &sql,
        ParseOptions {
            preserve_comments: false,
            mybatis_params: false,
        },
    );
    // Parse warnings are tolerated (the corpus contains dialect snippets);
    // statements that did parse are still collected.
    out.statements.into_iter().map(|si| si.statement).collect()
}

/// Text-marker SPJ classification, independent of the emitter.
fn is_spj(sql: &str) -> bool {
    let u = sql.to_uppercase();
    const OUT_OF_SLICE: &[&str] = &[
        "EXISTS",
        "IN (",
        "GROUP BY",
        "ORDER BY",
        "LIMIT",
        "OFFSET",
        "FETCH",
        "HAVING",
        "JOIN",
        "DISTINCT",
        "COUNT(",
        "SUM(",
        "AVG(",
        "MIN(",
        "MAX(",
        "ROWNUM",
        "CONNECT BY",
        "WITH ",
        "INTERSECT",
        "EXCEPT",
    ];
    !OUT_OF_SLICE.iter().any(|m| u.contains(m))
}

fn rule_of_case(dir: &Path) -> Option<String> {
    let toml = std::fs::read_to_string(dir.join("case.toml")).ok()?;
    for line in toml.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("rule =") {
            return Some(rest.trim().trim_matches('"').to_string());
        }
    }
    None
}

#[test]
fn spj_subset_emission_rate_is_at_least_90_percent() {
    let cases_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/regress/cases");
    assert!(
        cases_dir.is_dir(),
        "corpus not found at {}",
        cases_dir.display()
    );

    let mut total_spj = 0usize;
    let mut emitted = 0usize;
    let mut non_spj = 0usize;
    let mut failures: Vec<String> = Vec::new();

    let mut case_dirs: Vec<PathBuf> = std::fs::read_dir(&cases_dir)
        .expect("list cases")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    case_dirs.sort();

    for dir in &case_dirs {
        let schema_path = dir.join("schema.sql");
        let orig_path = dir.join("original.sql");
        let rew_path = dir.join("rewritten.sql");
        if !(schema_path.is_file() && orig_path.is_file() && rew_path.is_file()) {
            continue;
        }
        let (schema_infos, schema_errors) =
            Parser::parse_sql(&std::fs::read_to_string(&schema_path).unwrap_or_default());
        if !schema_errors.is_empty() {
            continue;
        }
        let schema_stmts: Vec<_> = schema_infos.into_iter().map(|si| si.statement).collect();
        let schema = extract_schema(&schema_stmts);
        let rule = rule_of_case(dir);

        for (label, path) in [("original", &orig_path), ("rewritten", &rew_path)] {
            for stmt in parse_file(path) {
                if !matches!(stmt, ogsql_parser::ast::Statement::Select(_)) {
                    continue;
                }
                let sql = std::fs::read_to_string(path).unwrap_or_default();
                if !is_spj(&sql) {
                    non_spj += 1;
                    continue;
                }
                total_spj += 1;
                let outcome = emit_program(&stmt, &stmt, &sql, &sql, &schema, rule.as_deref());
                match &outcome {
                    EmitOutcome::Program(_) | EmitOutcome::NoProofStrategy { .. } => emitted += 1,
                    EmitOutcome::Unsupported { reason } => failures.push(format!(
                        "{}/{}: {reason}",
                        dir.file_name().unwrap().to_string_lossy(),
                        label
                    )),
                }
            }
        }
    }

    assert!(
        total_spj >= 10,
        "corpus too small: only {total_spj} SPJ queries classified"
    );
    let rate = emitted as f64 / total_spj as f64;
    println!("SPJ emission: {emitted}/{total_spj} = {rate:.2} (non-SPJ skipped: {non_spj})");
    if !failures.is_empty() {
        println!("refusals:");
        for f in &failures {
            println!("  - {f}");
        }
    }
    assert!(
        rate >= 0.90,
        "SPJ emission rate {rate:.2} < 0.90; refusals: {failures:?}"
    );
}
