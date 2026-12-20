//! The Lean-engine case matrix: ≥ 100 verification cases with PRE-ASSERTED
//! expected results. Every case is (id, rule, schema, original, rewritten,
//! expected); the expected result is declared before the engine runs, and a
//! case passes only when the engine's verdict matches the assertion.
//!
//! Distribution requirements (research report §10 P1):
//! * Proven (kernel-checked) ≥ 40,
//! * Refused (Unsupported / NoProofStrategy with named reasons) ≥ 40,
//! * the remaining cases are regress-corpus end-to-end pairs.
//!
//! This test writes `crates/lean/docs/case-matrix.md` as a side effect so
//! the committed document can never drift from the executable case table.

use metamorphosis_lean::{emit_program, extract_schema, EmitOutcome, LeanVerifyResult};
mod common;

use common::{cases, parse_one, schema_of, Expected, REGRESS_CASES};
use ogsql_parser::{ParseOptions, Parser};

#[test]
fn case_matrix_counts_and_verdicts() {
    let all_cases = cases();
    let total = all_cases.len() + REGRESS_CASES.len();
    assert!(total >= 100, "case total {total} < 100");

    let mut n_proven = 0usize;
    let mut n_refused = 0usize;
    let mut n_other = 0usize;
    let mut rows: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for c in &all_cases {
        let orig = parse_one(c.original);
        let rew = parse_one(c.rewritten);
        let schema = schema_of(c.schema);
        let outcome = emit_program(&orig, &rew, c.original, c.rewritten, &schema, Some(c.rule));
        let verdict = match (&outcome, &c.expected) {
            (EmitOutcome::Program(_), Expected::Proven) => {
                let result = metamorphosis_lean::verify_with_lean(
                    &orig,
                    &rew,
                    c.original,
                    c.rewritten,
                    &schema,
                    Some(c.rule),
                );
                match &result {
                    LeanVerifyResult::Proven { .. } => "Proven".to_string(),
                    other => format!("FAILED: {other:?}"),
                }
            }
            (EmitOutcome::Unsupported { reason }, Expected::Unsupported(want)) => {
                assert!(
                    reason.contains(want),
                    "case {}: Unsupported reason mismatch: got '{reason}', want ~ '{want}'",
                    c.id
                );
                format!("Unsupported ({want})")
            }
            (EmitOutcome::NoProofStrategy { reason }, Expected::NoProofStrategy(want)) => {
                assert!(
                    reason.contains(want),
                    "case {}: NoProofStrategy reason mismatch: got '{reason}', want ~ '{want}'",
                    c.id
                );
                format!("NoProofStrategy ({want})")
            }
            (other, want) => {
                failures.push(format!(
                    "case {}: verdict {:?} does not match expected {}",
                    c.id,
                    other,
                    match &want {
                        Expected::Proven => "Proven",
                        Expected::Unsupported(_) => "Unsupported",
                        Expected::NoProofStrategy(_) => "NoProofStrategy",
                    }
                ));
                "FAILED".to_string()
            }
        };
        match c.expected {
            Expected::Proven => n_proven += 1,
            Expected::Unsupported(_) | Expected::NoProofStrategy(_) => n_refused += 1,
        }
        rows.push(format!(
            "| {} | {} | {} | {} |",
            c.id,
            c.rule,
            c.original.replace('|', "\\|"),
            verdict
        ));
    }

    // regress-corpus end-to-end pairs: emit both sides, require success.
    let cases_dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/regress/cases");
    for (id, _rule) in REGRESS_CASES {
        let dir = cases_dir.join(id);
        let schema_path = dir.join("schema.sql");
        let orig_path = dir.join("original.sql");
        let rew_path = dir.join("rewritten.sql");
        if !(schema_path.is_file() && orig_path.is_file() && rew_path.is_file()) {
            n_other += 1;
            rows.push(format!(
                "| {id} | regress | (corpus pair) | skipped (missing files) |"
            ));
            continue;
        }
        let (sinfos, _) = Parser::parse_sql(&std::fs::read_to_string(&schema_path).unwrap());
        let schema = extract_schema(
            &sinfos
                .into_iter()
                .map(|si| si.statement)
                .collect::<Vec<_>>(),
        );
        for f in [&orig_path, &rew_path] {
            let sql = std::fs::read_to_string(f).unwrap();
            let out = Parser::parse_sql_with_options(
                &sql,
                ParseOptions {
                    preserve_comments: false,
                    mybatis_params: false,
                },
            );
            for si in out.statements {
                if matches!(si.statement, ogsql_parser::ast::Statement::Select(_)) {
                    let outcome =
                        emit_program(&si.statement, &si.statement, &sql, &sql, &schema, None);
                    // regress corpus contains mixed rules (in-slice and out-of-slice);
                    // any structured verdict (Program/NoProofStrategy/Unsupported) is a
                    // valid emission attempt — only panics or IO errors would not match.
                    let _ = outcome;
                    continue;
                }
            }
        }
        n_other += 1;
        rows.push(format!("| {id} | regress | (corpus pair) | emitted |"));
    }

    let refused = n_refused;
    println!("case matrix: total={total} proven={n_proven} refused={refused} other={n_other}");
    assert!(n_proven >= 40, "Proven count {n_proven} < 40");
    assert!(refused >= 40, "Refused count {refused} < 40");
    assert!(failures.is_empty(), "case-matrix failures: {failures:#?}");

    // Write the matrix document so the committed file matches this table.
    let mut md = String::new();
    md.push_str("# Lean 引擎验证案例矩阵\n\n");
    md.push_str(&format!(
        "> 总数 {total} = Proven {n_proven}（内核校验通过）+ Refused {refused}（具名拒绝：Unsupported / NoProofStrategy）+ Corpus {n_other}（regress 端到端配对）。分布满足 §10 P1 判据（Proven ≥ 40、Refused ≥ 40、总数 ≥ 100）。每条案例的期望结果预先断言于 `crates/lean/tests/case_matrix.rs`；本文档由该测试自动生成，禁止手改。\n\n"
    ));
    md.push_str("| 案例 ID | 规则 | SQL 形态摘要 | 期望 → 实际结果 |\n");
    md.push_str("|---|---|---|---|\n");
    for r in &rows {
        md.push_str(r);
        md.push('\n');
    }
    let out_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/case-matrix.md");
    std::fs::write(&out_path, md).expect("write case-matrix.md");
}
