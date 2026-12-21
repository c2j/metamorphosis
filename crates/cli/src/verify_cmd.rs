//! `verify` subcommand — proves semantic equivalence between two SQL queries.
//!
//! Supports three verification engines:
//! - **qed** (default): metamorphosis-qed prover with embedded Z3
//! - **verieql**: bounded equivalence verification (OOPSLA 2024 algorithm)
//! - **lean**: ogsql2lean — emits a Lean 4 equivalence theorem against the
//!   `sqlsem` semantic library and kernel-checks it with `lake env lean`
//!   (zero Z3 dependency; requires `--rule` with a provable rule id)
//!
//! Requires DDL schema (via `--sql-dir` or `--schema` JSON).

use std::path::{Path, PathBuf};

use metamorphosis_core::extractor::collect_sql_files;
use metamorphosis_lean::LeanVerifyResult;
use metamorphosis_qed::prover::ProverConfig;
use metamorphosis_qed::schema::{extract_rich_schema, RichSchema};
use metamorphosis_qed::verify::{verify_rewrite, VerificationResult};
use metamorphosis_verieql::types::*;
use metamorphosis_verieql::VeriEql;
use ogsql_parser::ast::Statement;
use ogsql_parser::{ParseOptions, Parser};
use serde::Deserialize;

/// Available verification engines.
pub enum Engine {
    Qed,
    Verieql,
    Lean,
}

/// Options shared by all verification engines.
pub struct VerifyOptions<'a> {
    /// Output format: `"text"` or `"json"`.
    pub output: &'a str,
    /// VeriEQL tuple bound (unused by the QED engine).
    pub bound: usize,
    /// Exit with status 2 when the result is inconclusive (Unknown/Timeout).
    pub fail_on_inconclusive: bool,
    /// Rule id selecting the Lean proof strategy (`--rule`).
    pub rule: Option<&'a str>,
}

/// A table's schema entry in JSON — supports both legacy and new formats.
///
/// # Legacy format (backward compatible)
/// `{"id": "INTEGER", "name": "VARCHAR(100)"}`
///
/// # New format (with primary key)
/// `{"columns": {"id": "INTEGER", "name": "VARCHAR(100)"}, "primary_key": ["id"]}`
#[derive(Deserialize)]
#[serde(untagged)]
enum TableSchemaEntry {
    /// Legacy flat format: column names mapped to type strings.
    Legacy(std::collections::HashMap<String, String>),
    /// New structured format with optional primary key declaration.
    Structured {
        columns: std::collections::HashMap<String, String>,
        #[serde(default)]
        primary_key: Vec<String>,
    },
}

impl TableSchemaEntry {
    /// Returns the column-to-type map regardless of format.
    fn columns(&self) -> &std::collections::HashMap<String, String> {
        match self {
            Self::Legacy(cols) => cols,
            Self::Structured { columns, .. } => columns,
        }
    }

    /// Returns the primary key columns (empty for legacy format).
    fn primary_key(&self) -> &[String] {
        match self {
            Self::Legacy(_) => &[],
            Self::Structured { primary_key, .. } => primary_key,
        }
    }
}

// ── Public entrypoint ────────────────────────────────────────────────────

/// Run the `verify` subcommand.
///
/// Reads both SQL files, loads the DDL schema, invokes the selected
/// verification engine, and prints the result.
pub fn run_verify(
    original: PathBuf,
    rewritten: PathBuf,
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
    engine: Engine,
    opts: VerifyOptions<'_>,
) {
    let original_sql = read_file(&original);
    let rewritten_sql = read_file(&rewritten);

    match engine {
        Engine::Qed => run_verify_qed(
            &original_sql,
            &original,
            &rewritten_sql,
            &rewritten,
            schema_path,
            sql_dir,
            &opts,
        ),
        Engine::Verieql => {
            run_verify_verieql(&original_sql, &rewritten_sql, schema_path, sql_dir, &opts)
        }
        Engine::Lean => run_verify_lean(
            &original_sql,
            &original,
            &rewritten_sql,
            &rewritten,
            schema_path,
            sql_dir,
            &opts,
        ),
    }
}

// ── QED engine ──────────────────────────────────────────────────────────

fn run_verify_qed(
    original_sql: &str,
    original_path: &Path,
    rewritten_sql: &str,
    rewritten_path: &Path,
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
    opts: &VerifyOptions<'_>,
) {
    let schema = load_rich_schema(schema_path, sql_dir);

    let original_stmt = parse_single_query(original_sql, original_path);
    let rewritten_stmt = parse_single_query(rewritten_sql, rewritten_path);

    let config = ProverConfig::default();
    let result = match verify_rewrite(
        "cli-verify",
        &original_stmt,
        &rewritten_stmt,
        &schema,
        &config,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error: verification failed: {e}");
            std::process::exit(1);
        }
    };

    match opts.output {
        "json" => print_qed_json(&result),
        _ => print_qed_text(&result),
    }

    exit_with_qed_code(&result, opts.fail_on_inconclusive);
}

/// Exit-code contract (issue #47): `1` for a proven `NotEquivalent`
/// counterexample; `2` for inconclusive results (`Unknown`/`Timeout`) when
/// `--fail-on-inconclusive` is set; `0` otherwise so the command can gate CI
/// pipelines without failing on undecidable cases by default.
fn exit_with_qed_code(result: &VerificationResult, fail_on_inconclusive: bool) -> ! {
    use metamorphosis_qed::prover::ProofResult as QedProof;
    let code = match &result.proof {
        QedProof::NotEquivalent { .. } => 1,
        QedProof::Equivalent => 0,
        _ if fail_on_inconclusive => 2,
        _ => 0,
    };
    std::process::exit(code);
}

// ── Lean engine (ogsql2lean — third engine, kernel-checked) ─────────────

/// Run the Lean engine: build a `LeanSchema` from the DDL, emit the theorem
/// module, and kernel-check it with `lake env lean`.
///
/// Exit-code contract: `0` = proven (kernel-checked); `1` = Unproven (the
/// theorem was rejected — a real semantics gap or missing premise) or
/// toolchain failure; `2` = Unsupported (outside the verified SPJ slice) or
/// no proof strategy for the rule. Text/JSON output mirrors the QED engine.
fn run_verify_lean(
    original_sql: &str,
    original_path: &Path,
    rewritten_sql: &str,
    rewritten_path: &Path,
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
    opts: &VerifyOptions<'_>,
) {
    let schema = load_lean_schema(schema_path, sql_dir);
    let orig_stmt = parse_single_query(original_sql, original_path);
    let rew_stmt = parse_single_query(rewritten_sql, rewritten_path);

    let result = metamorphosis_lean::verify_with_lean(
        &orig_stmt,
        &rew_stmt,
        original_sql,
        rewritten_sql,
        &schema,
        opts.rule,
    );

    match opts.output {
        "json" => print_lean_json(&result),
        _ => print_lean_text(&result),
    }

    let code = match &result {
        LeanVerifyResult::Proven { .. } => 0,
        LeanVerifyResult::Unproven { .. } | LeanVerifyResult::ToolchainError { .. } => 1,
        _ => 2,
    };
    std::process::exit(code);
}

/// Build an ordered [`metamorphosis_lean::LeanSchema`] from a schema file
/// (JSON or DDL, auto-detected) or a directory of DDL `.sql` files.
///
/// `--schema` accepts the same JSON formats the QED/VeriEQL engines take
/// (`{"table": {"col": "type"}}` or with `columns`/`primary_key`), plus raw
/// DDL text — detection is by first non-whitespace byte. The Lean engine is
/// order-sensitive (column indices position into rows), so JSON-sourced DDL
/// preserves the schema's declaration (insertion) order.
fn load_lean_schema(
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
) -> metamorphosis_lean::LeanSchema {
    match (schema_path, sql_dir) {
        (Some(p), None) => {
            let content = read_file(&p);
            let ddl = schema_content_to_ddl(&content, &p);
            extract_lean_schema_from_ddl(&ddl, &p)
        }
        (None, Some(dir)) => {
            let files = match collect_sql_files(&dir) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!(
                        "Error: cannot scan schema directory '{}': {}",
                        dir.display(),
                        e
                    );
                    std::process::exit(1);
                }
            };
            let mut all_ddl = String::new();
            for path in &files {
                all_ddl.push_str(&read_sql_file(path));
                all_ddl.push('\n');
            }
            extract_lean_schema_from_ddl(&all_ddl, &dir)
        }
        (None, None) => {
            eprintln!("Error: --schema or --sql-dir is required for verify");
            std::process::exit(1);
        }
        (Some(_), Some(_)) => {
            eprintln!("Error: --schema and --sql-dir are mutually exclusive");
            std::process::exit(1);
        }
    }
}

/// Order-preserving string→string map: captures a JSON object's entries in
/// document order. Plain `HashMap`/`BTreeMap`/`Vec<(K, V)>` targets lose or
/// reject object order (serde_json's Map is unordered without the
/// `preserve_order` feature) — and the Lean engine is position-sensitive,
/// so the JSON schema's column order must reach the DDL verbatim (fourth
/// review N2).
#[derive(Debug, Clone)]
struct OrderedPairs(pub Vec<(String, String)>);

impl<'de> serde::Deserialize<'de> for OrderedPairs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = OrderedPairs;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object mapping names to strings")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut access: A,
            ) -> Result<Self::Value, A::Error> {
                let mut pairs = Vec::new();
                while let Some((k, v)) = access.next_entry::<String, String>()? {
                    pairs.push((k, v));
                }
                Ok(OrderedPairs(pairs))
            }
        }
        d.deserialize_map(V)
    }
}

/// JSON schema entry for the Lean engine, keeping column order as the
/// document gives it (fourth review N2: an alphabetical reorder made the
/// position-sensitive rules — in-to-join / not-in-to-anti-join /
/// eliminate-select-star — fail on the standard `--schema schema.json`
/// call).
#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
enum LeanSchemaEntry {
    /// `{"table": {"col": "type"}}`
    Legacy(OrderedPairs),
    /// `{"table": {"columns": {"col": "type"}, "primary_key": ["col"]}}`
    Structured {
        columns: OrderedPairs,
        #[serde(default)]
        primary_key: Vec<String>,
    },
}

impl LeanSchemaEntry {
    fn columns(&self) -> &[(String, String)] {
        match self {
            Self::Legacy(cols) => &cols.0,
            Self::Structured { columns, .. } => &columns.0,
        }
    }

    fn primary_key(&self) -> &[String] {
        match self {
            Self::Legacy(_) => &[],
            Self::Structured { primary_key, .. } => primary_key,
        }
    }
}

/// Order-preserving whole-schema object: `{table: entry}` in document order.
#[derive(Debug)]
struct LeanSchemaJson(pub Vec<(String, LeanSchemaEntry)>);

impl<'de> serde::Deserialize<'de> for LeanSchemaJson {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = LeanSchemaJson;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON schema object mapping table names to entries")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut access: A,
            ) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(kv) = access.next_entry::<String, LeanSchemaEntry>()? {
                    entries.push(kv);
                }
                Ok(LeanSchemaJson(entries))
            }
        }
        d.deserialize_map(V)
    }
}

/// Normalize a `--schema` file's content into DDL text: JSON schema maps are
/// converted with their document column order preserved (same JSON formats
/// as the QED/VeriEQL loaders); anything else is taken as DDL verbatim (and
/// validated by the parse below).
fn schema_content_to_ddl(content: &str, path: &Path) -> String {
    if content.trim_start().starts_with('{') {
        let LeanSchemaJson(entries) =
            serde_json::from_str::<LeanSchemaJson>(content).unwrap_or_else(|e| {
                eprintln!(
                    "Error: invalid schema JSON '{}': {} (for --engine lean the file must be schema JSON or DDL text)",
                    path.display(),
                    e
                );
                std::process::exit(1);
            });
        if entries.is_empty() {
            eprintln!("Error: schema JSON '{}' is empty", path.display());
            std::process::exit(1);
        }
        // A repeated table name takes its LAST definition, at the position of
        // its first appearance (mirrors `extract_schema`'s later-wins rule
        // while keeping the overall order stable).
        let mut ordered: Vec<(String, LeanSchemaEntry)> = Vec::new();
        for (name, entry) in entries {
            if let Some(slot) = ordered.iter_mut().find(|(n, _)| n == &name) {
                slot.1 = entry;
            } else {
                ordered.push((name, entry));
            }
        }
        let mut ddl = String::new();
        for (table_name, entry) in &ordered {
            ddl.push_str("CREATE TABLE ");
            ddl.push_str(table_name);
            ddl.push_str(" (");
            // A PRIMARY KEY implies NOT NULL; the Lean engine derives its
            // NOT NULL theorems from *column-level* constraints, so single-
            // column keys go inline (`id INTEGER PRIMARY KEY`, matching the
            // DDL fixtures) and composite keys get NOT NULL per column plus
            // the table-level clause.
            let pk = entry.primary_key();
            let mut defs: Vec<String> = entry
                .columns()
                .iter()
                .map(|(name, typ)| {
                    let base = format!("{name} {}", typ.to_uppercase());
                    // Composite keys: NOT NULL per pk column — but skip when
                    // the declared type already carries it (avoids
                    // `NOT NULL NOT NULL`).
                    if pk.len() > 1
                        && pk.iter().any(|c| c.eq_ignore_ascii_case(name))
                        && !base.contains("NOT NULL")
                    {
                        format!("{base} NOT NULL")
                    } else {
                        base
                    }
                })
                .collect();
            match pk.len() {
                0 => {}
                1 => {
                    // A pk naming a column that does not exist was silently
                    // dropped, quietly weakening the schema — fail loudly
                    // instead (fifth review §二.4).
                    match defs.iter_mut().find(|d| {
                        d.split_whitespace()
                            .next()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&pk[0]))
                    }) {
                        Some(d) => d.push_str(" PRIMARY KEY"),
                        None => {
                            eprintln!(
                                "Error: schema JSON '{}': primary_key column '{}' not found among the columns of table '{table_name}'",
                                path.display(),
                                pk[0]
                            );
                            std::process::exit(1);
                        }
                    }
                }
                _ => defs.push(format!("PRIMARY KEY ({})", pk.join(", "))),
            }
            ddl.push_str(&defs.join(", "));
            ddl.push_str(");\n");
        }
        ddl
    } else {
        content.to_string()
    }
}

fn extract_lean_schema_from_ddl(ddl: &str, source: &Path) -> metamorphosis_lean::LeanSchema {
    let (stmt_infos, errors) = Parser::parse_sql(ddl);
    if !errors.is_empty() {
        eprintln!(
            "Error: failed to parse schema from '{}': {:?}",
            source.display(),
            errors
        );
        std::process::exit(1);
    }
    let stmts: Vec<Statement> = stmt_infos.into_iter().map(|si| si.statement).collect();
    let schema = metamorphosis_lean::extract_schema(&stmts);
    if schema.tables.is_empty() {
        eprintln!(
            "Error: no CREATE TABLE found in schema source '{}'",
            source.display()
        );
        std::process::exit(1);
    }
    schema
}

fn print_lean_text(result: &LeanVerifyResult) {
    match result {
        LeanVerifyResult::Proven {
            elapsed_ms,
            artifact,
        } => {
            println!("✓ Equivalent (Lean kernel-checked in {elapsed_ms}ms)");
            println!("  Theorem: {}", artifact.display());
        }
        LeanVerifyResult::Unproven { reason, artifact } => {
            println!("? Unproven (theorem rejected — unprovable or premise missing)");
            println!("  {reason}");
            println!("  Module: {}", artifact.display());
        }
        LeanVerifyResult::Unsupported { reason } => {
            println!("× Unsupported (outside verified slice): {reason}");
        }
        LeanVerifyResult::NoProofStrategy { reason } => {
            println!("× No proof strategy: {reason}");
            println!(
                "× No proof strategy for this rule — provable rules: {:?}",
                metamorphosis_lean::PROVABLE_RULES
            );
        }
        LeanVerifyResult::ToolchainError { message } => {
            println!("× Lean toolchain error: {message}");
        }
    }
}

fn print_lean_json(result: &LeanVerifyResult) {
    let (outcome, extra): (&str, serde_json::Value) = match result {
        LeanVerifyResult::Proven {
            elapsed_ms,
            artifact,
        } => (
            "Equivalent",
            serde_json::json!({
                "elapsed_ms": elapsed_ms,
                "theorem": artifact.display().to_string(),
            }),
        ),
        LeanVerifyResult::Unproven { reason, artifact } => (
            "Unproven",
            serde_json::json!({
                "reason": reason,
                "theorem": artifact.display().to_string(),
            }),
        ),
        LeanVerifyResult::Unsupported { reason } => {
            ("Unsupported", serde_json::json!({ "reason": reason }))
        }
        LeanVerifyResult::NoProofStrategy { reason } => (
            "NoProofStrategy",
            serde_json::json!({ "reason": reason, "provable_rules": metamorphosis_lean::PROVABLE_RULES }),
        ),
        LeanVerifyResult::ToolchainError { message } => {
            ("ToolchainError", serde_json::json!({ "reason": message }))
        }
    };
    let mut obj = serde_json::json!({
        "result": outcome,
        "engine": "lean",
    });
    if let Some(fields) = extra.as_object() {
        for (k, v) in fields {
            obj[k] = v.clone();
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&obj).expect("JSON serialization failed")
    );
}

// ── VeriEQL engine ──────────────────────────────────────────────────────

fn run_verify_verieql(
    original_sql: &str,
    rewritten_sql: &str,
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
    opts: &VerifyOptions<'_>,
) {
    let schema = load_verieql_schema(schema_path, sql_dir);
    let constraints = serde_json::json!(null);

    let result = match VeriEql::verify(
        original_sql,
        rewritten_sql,
        &schema,
        &constraints,
        Bound(opts.bound),
        Semantics::Bag,
    ) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("Error: VeriEQL verification failed: {e}");
            std::process::exit(1);
        }
    };

    match opts.output {
        "json" => print_verieql_json(&result, original_sql, rewritten_sql),
        _ => print_verieql_text(&result, original_sql, rewritten_sql),
    }

    // Same exit-code contract as the QED engine (issue #47): 1 on a proven
    // NotEquivalent, 2 on Unknown when --fail-on-inconclusive is set.
    let code = match &result.result {
        ProofResult::NotEquivalent { .. } => 1,
        ProofResult::Unknown { .. } if opts.fail_on_inconclusive => 2,
        _ => 0,
    };
    std::process::exit(code);
}

// ── Schema loading ───────────────────────────────────────────────────────

/// Load a [`RichSchema`] for the QED engine.
fn load_rich_schema(schema_path: Option<PathBuf>, sql_dir: Option<PathBuf>) -> RichSchema {
    match (schema_path, sql_dir) {
        (Some(p), None) => load_schema_from_json(p),
        (None, Some(dir)) => load_schema_from_dir(dir),
        (None, None) => {
            eprintln!("Error: --schema or --sql-dir is required for verify");
            std::process::exit(1);
        }
        (Some(_), Some(_)) => {
            eprintln!("Error: --schema and --sql-dir are mutually exclusive");
            std::process::exit(1);
        }
    }
}

/// Load a [`Vec<TableSchema>`] for the VeriEQL engine.
fn load_verieql_schema(schema_path: Option<PathBuf>, sql_dir: Option<PathBuf>) -> Vec<TableSchema> {
    match (schema_path, sql_dir) {
        (Some(p), None) => load_verieql_schema_from_json(p),
        (None, Some(dir)) => load_verieql_schema_from_dir(dir),
        (None, None) => {
            eprintln!("Error: --schema or --sql-dir is required for verify");
            std::process::exit(1);
        }
        (Some(_), Some(_)) => {
            eprintln!("Error: --schema and --sql-dir are mutually exclusive");
            std::process::exit(1);
        }
    }
}

/// Build DDL statements from schema entries, including `PRIMARY KEY` clauses
/// when primary key info is present (new JSON format).
fn schema_entries_to_ddl(schema: &std::collections::HashMap<String, TableSchemaEntry>) -> String {
    let mut ddl = String::new();
    for (table_name, entry) in schema {
        ddl.push_str("CREATE TABLE ");
        ddl.push_str(table_name);
        ddl.push_str(" (");
        let mut defs: Vec<String> = entry
            .columns()
            .iter()
            .map(|(name, typ)| format!("{} {}", name, typ.to_uppercase()))
            .collect();
        let pk = entry.primary_key();
        if !pk.is_empty() {
            defs.push(format!("PRIMARY KEY ({})", pk.join(", ")));
        }
        ddl.push_str(&defs.join(", "));
        ddl.push_str(");\n");
    }
    ddl
}

/// Build a [`RichSchema`] from a JSON schema file.
///
/// Supports both legacy format (`{"table": {"col": "type"}}`) and the new
/// format (`{"table": {"columns": {...}, "primary_key": [...]}}`) with
/// primary key declarations.
fn load_schema_from_json(path: PathBuf) -> RichSchema {
    let content = read_file(&path);

    let schema_map: std::collections::HashMap<String, TableSchemaEntry> =
        serde_json::from_str(&content).unwrap_or_else(|e| {
            eprintln!("Error: invalid schema JSON '{}': {}", path.display(), e);
            std::process::exit(1);
        });

    if schema_map.is_empty() {
        eprintln!("Error: schema JSON '{}' is empty", path.display());
        std::process::exit(1);
    }

    let ddl = schema_entries_to_ddl(&schema_map);
    parse_and_extract(&ddl)
}

/// Build a [`RichSchema`] from a directory of `.sql` DDL files.
///
/// Reads all `.sql` files (sorted), concatenates them, parses the
/// combined DDL, and extracts the rich schema.
fn load_schema_from_dir(dir: PathBuf) -> RichSchema {
    let files = match collect_sql_files(&dir) {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "Error: cannot scan schema directory '{}': {}",
                dir.display(),
                e
            );
            std::process::exit(1);
        }
    };

    let mut all_ddl = String::new();
    for path in &files {
        let content = read_sql_file(path);
        if content.is_empty() {
            eprintln!("Warning: empty content in '{}'", path.display());
        } else {
            all_ddl.push_str(&content);
            all_ddl.push('\n');
        }
    }

    if all_ddl.trim().is_empty() {
        eprintln!(
            "Error: no readable content in .sql files under '{}'",
            dir.display()
        );
        std::process::exit(1);
    }

    parse_and_extract(&all_ddl)
}

/// Parse a DDL string and extract a [`RichSchema`].
fn parse_and_extract(ddl: &str) -> RichSchema {
    let (stmt_infos, _errors) = Parser::parse_sql(ddl);
    let stmts: Vec<Statement> = stmt_infos.into_iter().map(|si| si.statement).collect();
    extract_rich_schema(&stmts)
}

fn load_verieql_schema_from_json(path: PathBuf) -> Vec<TableSchema> {
    let content = read_file(&path);

    let schema_map: std::collections::HashMap<String, TableSchemaEntry> =
        serde_json::from_str(&content).unwrap_or_else(|e| {
            eprintln!("Error: invalid schema JSON '{}': {}", path.display(), e);
            std::process::exit(1);
        });

    if schema_map.is_empty() {
        eprintln!("Error: schema JSON '{}' is empty", path.display());
        std::process::exit(1);
    }

    schema_map_to_verieql(&schema_map)
}

fn load_verieql_schema_from_dir(dir: PathBuf) -> Vec<TableSchema> {
    let rich = load_schema_from_dir(dir);
    rich_schema_to_verieql(&rich)
}

fn schema_map_to_verieql(
    map: &std::collections::HashMap<String, TableSchemaEntry>,
) -> Vec<TableSchema> {
    map.iter()
        .map(|(table_name, entry)| TableSchema {
            name: table_name.clone(),
            columns: entry
                .columns()
                .iter()
                .map(|(col_name, col_type)| ColumnDef {
                    name: col_name.clone(),
                    col_type: sql_type_to_verieql(col_type),
                })
                .collect(),
        })
        .collect()
}

fn rich_schema_to_verieql(schema: &RichSchema) -> Vec<TableSchema> {
    schema
        .tables
        .iter()
        .map(|(table_name, info)| TableSchema {
            name: table_name.clone(),
            columns: info
                .columns
                .iter()
                .map(|col| ColumnDef {
                    name: col.name.clone(),
                    col_type: sql_type_to_verieql(&col.data_type),
                })
                .collect(),
        })
        .collect()
}

fn sql_type_to_verieql(ty: &str) -> ColumnType {
    match ty.to_uppercase() {
        t if t.starts_with("INT") || t.starts_with("BIGINT") || t.starts_with("SMALLINT") => {
            ColumnType::Integer
        }
        t if t.starts_with("VARCHAR")
            || t.starts_with("CHAR")
            || t.starts_with("TEXT")
            || t.starts_with("CLOB") =>
        {
            ColumnType::Varchar
        }
        t if t.starts_with("BOOL") => ColumnType::Boolean,
        t if t.starts_with("DATE") || t.starts_with("TIMESTAMP") || t.starts_with("TIME") => {
            ColumnType::Date
        }
        t if t.starts_with("FLOAT")
            || t.starts_with("DOUBLE")
            || t.starts_with("NUMERIC")
            || t.starts_with("DECIMAL")
            || t.starts_with("REAL") =>
        {
            ColumnType::Float
        }
        _ => ColumnType::Integer,
    }
}

// ── SQL file parsing ─────────────────────────────────────────────────────

/// Read a file to a string with encoding detection.
///
/// Tries UTF-8 first, then GBK (common in Chinese SQL DDL files), and
/// falls back to lossy UTF-8 replacement so the file content is always
/// recoverable regardless of encoding.
fn read_sql_file(path: &Path) -> String {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error: cannot read '{}': {}", path.display(), e);
            std::process::exit(1);
        }
    };

    // Fast path: try UTF-8
    if let Ok(s) = std::str::from_utf8(&bytes) {
        return s.to_string();
    }

    // Try GBK (common encoding for Chinese SQL files)
    let (cow, _encoding_used, _had_errors) = encoding_rs::GBK.decode(&bytes);
    if !cow.is_empty() {
        return cow.into_owned();
    }

    // Final fallback: lossy UTF-8 replacement
    tracing::warn!(
        "file '{}' is neither valid UTF-8 nor GBK; replacing invalid sequences",
        path.display()
    );
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Read a file to a string, exiting with an error on failure.
///
/// Uses [`read_sql_file`] for encoding-aware reading.
fn read_file(path: &Path) -> String {
    read_sql_file(path)
}

/// Parse a SQL string and extract exactly one statement.
///
/// Exits with an error if the file contains 0 or 2+ statements.
fn parse_single_query(sql: &str, file: &Path) -> Statement {
    let parse_output = Parser::parse_sql_with_options(
        sql,
        ParseOptions {
            preserve_comments: false,
            mybatis_params: false,
        },
    );

    if !parse_output.errors.is_empty() {
        for err in &parse_output.errors {
            eprintln!("Parse warning: {:?}", err);
        }
    }

    let stmts: Vec<Statement> = parse_output
        .statements
        .into_iter()
        .map(|si| si.statement)
        .collect();

    if stmts.is_empty() {
        eprintln!(
            "Error: '{}' contains 0 SQL statements (expected exactly 1)",
            file.display()
        );
        std::process::exit(1);
    }
    if stmts.len() > 1 {
        eprintln!(
            "Error: '{}' contains {} SQL statements (expected exactly 1)",
            file.display(),
            stmts.len()
        );
        std::process::exit(1);
    }

    stmts.into_iter().next().expect("just verified non-empty")
}

// ── Output formatting (QED) ─────────────────────────────────────────────

fn print_qed_text(result: &VerificationResult) {
    match &result.proof {
        metamorphosis_qed::prover::ProofResult::Equivalent => {
            println!("✓ Equivalent (proven in {}ms)", result.elapsed_ms);
        }
        metamorphosis_qed::prover::ProofResult::NotEquivalent { counterexample } => {
            println!("✗ Not Equivalent");

            match (&result.original_columns, &result.rewritten_columns) {
                (Some(orig), Some(rew)) => {
                    if orig.len() != rew.len() {
                        println!(
                            "  Column count: {} (original) vs {} (rewritten)",
                            orig.len(),
                            rew.len()
                        );
                        if orig.len() > rew.len() {
                            let missing: Vec<&str> = orig
                                .iter()
                                .filter(|c| !rew.contains(c))
                                .map(|s| s.as_str())
                                .collect();
                            if !missing.is_empty() {
                                println!("  Missing from rewrite: {}", missing.join(", "));
                            }
                        } else {
                            let extra: Vec<&str> = rew
                                .iter()
                                .filter(|c| !orig.contains(c))
                                .map(|s| s.as_str())
                                .collect();
                            if !extra.is_empty() {
                                println!("  Extra columns in rewrite: {}", extra.join(", "));
                            }
                        }
                    } else if orig != rew {
                        println!("  Column order differs:");
                        println!("    Original:  {}", orig.join(", "));
                        println!("    Rewritten: {}", rew.join(", "));
                    }
                }
                (Some(orig), None) => {
                    println!("  Original columns ({}): {}", orig.len(), orig.join(", "));
                }
                (None, Some(rew)) => {
                    println!("  Rewritten columns ({}): {}", rew.len(), rew.join(", "));
                }
                (None, None) => {}
            }

            if let Some(ce) = counterexample {
                println!("  Counterexample: {ce}");
            }
        }
        metamorphosis_qed::prover::ProofResult::Unknown { reason } => {
            println!("? Unknown: {reason}");
        }
        metamorphosis_qed::prover::ProofResult::Timeout { seconds } => {
            println!("? Timeout after {seconds}s");
        }
        _ => {
            println!("? Unexpected proof result: {:?}", result.proof);
        }
    }
    println!("  Original:  {}", result.original_sql);
    println!("  Rewritten: {}", result.rewritten_sql);
}

fn print_qed_json(result: &VerificationResult) {
    let outcome = match &result.proof {
        metamorphosis_qed::prover::ProofResult::Equivalent => "Equivalent",
        metamorphosis_qed::prover::ProofResult::NotEquivalent { .. } => "NotEquivalent",
        metamorphosis_qed::prover::ProofResult::Unknown { .. } => "Unknown",
        metamorphosis_qed::prover::ProofResult::Timeout { .. } => "Timeout",
        _ => "Unknown",
    };

    let mut obj = serde_json::json!({
        "result": outcome,
        "original": result.original_sql,
        "rewritten": result.rewritten_sql,
        "elapsed_ms": result.elapsed_ms,
        "engine": "qed",
    });

    if let Some(orig) = &result.original_columns {
        obj["original_columns"] = serde_json::json!(orig);
    }
    if let Some(rew) = &result.rewritten_columns {
        obj["rewritten_columns"] = serde_json::json!(rew);
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&obj).expect("JSON serialization failed")
    );
}

// ── Output formatting (VeriEQL) ──────────────────────────────────────────

fn print_verieql_text(
    report: &metamorphosis_verieql::types::ProofReport,
    original_sql: &str,
    rewritten_sql: &str,
) {
    use metamorphosis_verieql::types::ProofResult;
    match &report.result {
        ProofResult::Equivalent => {
            println!(
                "✓ Equivalent (VeriEQL, bound={}, translate={}ms, solve={}ms)",
                report.bound.0, report.translate_ms, report.solve_ms
            );
        }
        ProofResult::NotEquivalent { counterexample } => {
            println!("✗ Not Equivalent (VeriEQL, bound={})", report.bound.0);
            if !counterexample.tables.is_empty() {
                println!("  Counterexample:");
                for table in &counterexample.tables {
                    println!("    {}:", table.name);
                    for row in &table.rows {
                        println!("      [{}]", row.join(", "));
                    }
                }
            }
        }
        ProofResult::Unknown { reason } => {
            println!("? Unknown (VeriEQL): {reason}");
        }
    }
    println!("  Original:  {original_sql}");
    println!("  Rewritten: {rewritten_sql}");
}

fn print_verieql_json(
    report: &metamorphosis_verieql::types::ProofReport,
    original_sql: &str,
    rewritten_sql: &str,
) {
    use metamorphosis_verieql::types::ProofResult;
    let outcome = match &report.result {
        ProofResult::Equivalent => "Equivalent",
        ProofResult::NotEquivalent { .. } => "NotEquivalent",
        ProofResult::Unknown { .. } => "Unknown",
    };

    let obj = serde_json::json!({
        "result": outcome,
        "original": original_sql,
        "rewritten": rewritten_sql,
        "engine": "verieql",
        "bound": report.bound.0,
        "translate_ms": report.translate_ms,
        "solve_ms": report.solve_ms,
    });

    println!(
        "{}",
        serde_json::to_string_pretty(&obj).expect("JSON serialization failed")
    );
}
