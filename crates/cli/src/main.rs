use clap::{Parser as ClapParser, Subcommand, ValueEnum};
use metamorphosis_core::extractor::extract_schema_from_dir;
use metamorphosis_core::types::RewriteAction;
use metamorphosis_core::{RewriteConfig, RewriteContext, RewriteEngine, RuleRegistry};
use ogsql_parser::analyzer::schema::SchemaMap;
use ogsql_parser::formatter::SqlFormatter;
use ogsql_parser::{ParseOptions, Parser, StatementInfo};
use std::io::Read;
use std::path::{Path, PathBuf};

mod inline_cmd;
pub(crate) mod provenance;
mod verify_cmd;

#[derive(ValueEnum, Clone, Debug)]
enum OutputFormat {
    Text,
    Json,
    Tsv,
    Csv,
    /// Only output the generated probe SQL (one statement per entry, `;` terminated)
    #[clap(name = "sql-only")]
    SqlOnly,
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputFormat::Text => write!(f, "text"),
            OutputFormat::Json => write!(f, "json"),
            OutputFormat::Tsv => write!(f, "tsv"),
            OutputFormat::Csv => write!(f, "csv"),
            OutputFormat::SqlOnly => write!(f, "sql-only"),
        }
    }
}

#[derive(ValueEnum, Clone, Debug, Default)]
enum InputFormat {
    #[default]
    Sql,
    Csv,
}

#[derive(ValueEnum, Clone, Debug, Default)]
enum VerifyEngine {
    #[default]
    Qed,
    Verieql,
    /// ogsql2lean — emit a Lean 4 equivalence theorem and kernel-check it
    /// (requires `--rule`; see crates/lean)
    Lean,
}

impl std::fmt::Display for InputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InputFormat::Sql => write!(f, "sql"),
            InputFormat::Csv => write!(f, "csv"),
        }
    }
}

fn resolve_input_format(file: Option<&Path>, explicit: Option<InputFormat>) -> InputFormat {
    explicit.unwrap_or_else(|| {
        let p = match file {
            Some(p) => p,
            None => return InputFormat::Sql,
        };
        match p.extension().and_then(|e| e.to_str()) {
            Some("csv") => InputFormat::Csv,
            _ => InputFormat::Sql,
        }
    })
}

/// Resolve SQL input from an optional file path.
/// * `None` — read stdin
/// * `Some("-")` — read stdin
/// * `Some(path)` — read file
///
/// Returns (sql_content, source_label).
fn resolve_input(file: &Option<PathBuf>) -> (String, String) {
    match file {
        None => {
            let mut sql = String::new();
            std::io::stdin()
                .read_to_string(&mut sql)
                .unwrap_or_else(|e| {
                    eprintln!("Error: cannot read from stdin: {}", e);
                    std::process::exit(1);
                });
            (sql, "<stdin>".to_string())
        }
        Some(p) if p.to_str() == Some("-") => {
            let mut sql = String::new();
            std::io::stdin()
                .read_to_string(&mut sql)
                .unwrap_or_else(|e| {
                    eprintln!("Error: cannot read from stdin: {}", e);
                    std::process::exit(1);
                });
            (sql, "<stdin>".to_string())
        }
        Some(p) => {
            let sql = std::fs::read_to_string(p).unwrap_or_else(|e| {
                eprintln!("Error: cannot read '{}': {}", p.display(), e);
                std::process::exit(1);
            });
            (sql, p.to_string_lossy().to_string())
        }
    }
}

#[derive(ClapParser)]
#[command(
    name = "metamorphosis",
    version,
    about = "SQL semantic rewriting & data quality probe engine"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Rewrite SQL using Safe (and optionally Conditional) rules
    Rewrite {
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        version: Option<String>,
        #[arg(long, conflicts_with = "sql_dir")]
        schema: Option<PathBuf>,
        #[arg(long, conflicts_with = "schema")]
        sql_dir: Option<PathBuf>,
        #[arg(long)]
        rules: Option<String>,
        #[arg(long)]
        procedure: Option<PathBuf>,
        #[arg(long)]
        from_procedure: bool,
        #[arg(long, value_name = "FORMAT")]
        input_format: Option<InputFormat>,
        #[arg(long)]
        mybatis: bool,
    },
    /// Generate suggestions using Manual rules (never rewrites)
    Suggest {
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        version: Option<String>,
        #[arg(long, conflicts_with = "sql_dir")]
        schema: Option<PathBuf>,
        #[arg(long, conflicts_with = "schema")]
        sql_dir: Option<PathBuf>,
        #[arg(long)]
        rules: Option<String>,
        #[arg(short = 'o', default_value_t = OutputFormat::Text)]
        output: OutputFormat,
        #[arg(long)]
        procedure: Option<PathBuf>,
        #[arg(long)]
        from_procedure: bool,
        #[arg(long, value_name = "FORMAT")]
        input_format: Option<InputFormat>,
        #[arg(long)]
        mybatis: bool,
    },
    /// List all built-in rules with their metadata
    ShowRules,
    /// Verify semantic equivalence of two SQL queries using Z3 SMT solver
    Verify {
        /// Original SQL file
        original: PathBuf,
        /// Rewritten SQL file
        rewritten: PathBuf,
        #[arg(long, conflicts_with = "sql_dir")]
        schema: Option<PathBuf>,
        #[arg(long, conflicts_with = "schema")]
        sql_dir: Option<PathBuf>,
        #[arg(long, default_value = "qed")]
        engine: VerifyEngine,
        #[arg(long, default_value_t = 2)]
        bound: usize,
        #[arg(short = 'o', long, default_value = "text")]
        output: String,
        /// Rewrite rule id selecting the Lean proof strategy (engine=lean)
        #[arg(long)]
        rule: Option<String>,
        /// Exit with status 2 when verification is inconclusive (Unknown/Timeout)
        #[arg(long)]
        fail_on_inconclusive: bool,
    },
    /// Replace parameters/placeholders with literal values to produce executable SQL
    Inline {
        #[arg(long)]
        file: Option<PathBuf>,
        /// Named parameter, type inferred (repeatable): --param status=active
        ///
        /// Value type is inferred (integer / float / boolean / NULL /
        /// single-quoted string / leading-zero code). Typed casts are
        /// supported: --param "d='20260101'::date" -> '20260101'::date.
        /// Wrap values that contain quotes or `::` casts in DOUBLE quotes
        /// so the shell preserves them (otherwise e.g. `'x'::date` arrives
        /// as `x::date` and `x` is inferred as a non-string type).
        #[arg(long = "param")]
        params_named: Vec<String>,
        /// Named parameter forced to String type, bypassing type inference
        /// (repeatable): --param-string code=1 → '1' (not integer 1).
        /// Use for single-digit values, or when infer_value misclassifies.
        #[arg(long = "param-string")]
        params_string: Vec<String>,
        /// Positional parameter value in order (repeatable): --val active --val 1.
        /// Same type inference (and cast support) as --param.
        #[arg(long = "val")]
        params_positional: Vec<String>,
        /// Load parameters from JSON file
        #[arg(long)]
        params_file: Option<PathBuf>,
        #[arg(long)]
        mybatis: bool,
        #[arg(long)]
        procedure: Option<PathBuf>,
        #[arg(long)]
        from_procedure: bool,
        #[arg(short = 'o', long = "output", default_value_t = OutputFormat::SqlOnly)]
        output: OutputFormat,
    },
    /// Start MCP server over stdio (for AI assistant integration)
    Mcp,
}

fn main() {
    let cli = Cli::parse();

    if matches!(cli.command, Command::Mcp) {
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_max_level(tracing::Level::WARN)
            .init();
    } else {
        tracing_subscriber::fmt::init();
    }

    match cli.command {
        Command::Rewrite {
            file,
            version,
            schema,
            sql_dir,
            rules,
            procedure,
            from_procedure,
            input_format,
            mybatis,
        } => run_rewrite(
            file,
            version.as_deref(),
            schema,
            sql_dir,
            rules,
            procedure,
            from_procedure,
            input_format,
            mybatis,
        ),
        Command::Suggest {
            file,
            version,
            schema,
            sql_dir,
            rules,
            output,
            procedure,
            from_procedure,
            input_format,
            mybatis,
        } => run_suggest(
            file,
            version.as_deref(),
            schema,
            sql_dir,
            rules,
            output,
            procedure,
            from_procedure,
            input_format,
            mybatis,
        ),
        Command::ShowRules => run_show_rules(),
        Command::Verify {
            original,
            rewritten,
            schema,
            sql_dir,
            engine,
            bound,
            output,
            rule,
            fail_on_inconclusive,
        } => verify_cmd::run_verify(
            original,
            rewritten,
            schema,
            sql_dir,
            match engine {
                VerifyEngine::Qed => verify_cmd::Engine::Qed,
                VerifyEngine::Verieql => verify_cmd::Engine::Verieql,
                VerifyEngine::Lean => verify_cmd::Engine::Lean,
            },
            verify_cmd::VerifyOptions {
                output: &output,
                bound,
                rule: rule.as_deref(),
                fail_on_inconclusive,
            },
        ),
        Command::Inline {
            file,
            params_named,
            params_string,
            params_positional,
            params_file,
            mybatis,
            procedure,
            from_procedure,
            output,
        } => inline_cmd::run_inline(
            file,
            params_named,
            params_string,
            params_positional,
            params_file,
            mybatis,
            procedure,
            from_procedure,
            output,
        ),
        Command::Mcp => {
            if let Err(e) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to create tokio runtime")
                .block_on(metamorphosis_mcp::run_stdio())
            {
                eprintln!("MCP server error: {e}");
                std::process::exit(1);
            }
        }
    }
}

/// Load SQL statements from a CSV file where each record is one SQL statement.
/// Returns (1-based start line number, sql text) pairs, skipping empty and comment records.
/// Supports RFC 4180 quoted fields — a quoted value may span multiple lines.
fn load_csv_sql(file: &Path) -> Vec<(usize, String)> {
    // Read as bytes first, then decode with UTF-8 → GBK fallback.
    // Chinese Windows / Excel exports CSVs as GBK/GB2312, which is not
    // valid UTF-8 and would make `read_to_string` fail outright with
    // "stream did not contain valid UTF-8". Mirrors `verify_cmd::read_sql_file`.
    let bytes = std::fs::read(file).unwrap_or_else(|e| {
        eprintln!("Error: cannot read '{}': {}", file.display(), e);
        std::process::exit(1);
    });

    let content = if let Ok(s) = std::str::from_utf8(&bytes) {
        s.to_string()
    } else {
        let (cow, _encoding_used, _had_errors) = encoding_rs::GBK.decode(&bytes);
        if !cow.is_empty() {
            cow.into_owned()
        } else {
            tracing::warn!(
                "file '{}' is neither valid UTF-8 nor GBK; replacing invalid sequences",
                file.display()
            );
            String::from_utf8_lossy(&bytes).into_owned()
        }
    };

    // Strip UTF-8 BOM if present (common in Windows-exported CSVs)
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);

    let mut results: Vec<(usize, String)> = Vec::new();
    let mut chars = content.chars().peekable();
    let mut line_num: usize = 1;
    let mut field_start_line: usize;

    loop {
        // Skip leading commas (empty columns before the SQL field)
        while chars.peek() == Some(&',') {
            chars.next();
        }

        // End of line or end of input
        match chars.peek() {
            None => break,
            Some(&'\r') => {
                chars.next();
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line_num += 1;
                continue;
            }
            Some(&'\n') => {
                chars.next();
                line_num += 1;
                continue;
            }
            _ => {}
        }

        field_start_line = line_num;

        // Read one field (quoted or unquoted)
        let field = if chars.peek() == Some(&'"') {
            chars.next(); // consume opening quote
            let mut buf = String::new();
            loop {
                match chars.next() {
                    None => break,
                    Some('"') => {
                        if chars.peek() == Some(&'"') {
                            chars.next();
                            buf.push('"');
                        } else {
                            // End of quoted field
                            break;
                        }
                    }
                    Some('\r') => {
                        buf.push('\r');
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                            buf.push('\n');
                        }
                        line_num += 1;
                    }
                    Some('\n') => {
                        buf.push('\n');
                        line_num += 1;
                    }
                    Some(c) => buf.push(c),
                }
            }
            buf
        } else {
            // Unquoted field: read until comma or end of line
            let mut buf = String::new();
            loop {
                match chars.peek() {
                    None | Some(&',') | Some(&'\r') | Some(&'\n') => break,
                    Some(&c) => {
                        buf.push(c);
                        chars.next();
                    }
                }
            }
            buf
        };

        // Skip trailing commas (empty columns after the SQL field) until end of line
        while chars.peek() == Some(&',') {
            chars.next();
        }
        match chars.peek() {
            Some(&'\r') => {
                chars.next();
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line_num += 1;
            }
            Some(&'\n') => {
                chars.next();
                line_num += 1;
            }
            _ => {}
        }

        let trimmed = field.trim();

        // When the first non-empty, non-comment field is a single-word
        // identifier (e.g. "sql", "query"), treat it as a CSV header row
        // and skip it rather than trying to parse it as a SQL statement.
        let is_single_word = !trimmed.is_empty()
            && trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if results.is_empty() && is_single_word {
            continue;
        }

        let is_single_line = !trimmed.contains('\n');
        let looks_like_comment =
            trimmed.starts_with('#') || (is_single_line && trimmed.starts_with("--"));
        if !trimmed.is_empty() && !looks_like_comment {
            results.push((field_start_line, trimmed.to_string()));
        }
    }

    results
}

fn load_schema(schema_path: Option<PathBuf>, sql_dir: Option<PathBuf>) -> Option<SchemaMap> {
    match (schema_path, sql_dir) {
        (Some(p), None) => {
            let content = std::fs::read_to_string(&p).unwrap_or_else(|e| {
                eprintln!("Error: cannot read schema '{}': {}", p.display(), e);
                std::process::exit(1);
            });
            Some(serde_json::from_str(&content).unwrap_or_else(|e| {
                eprintln!("Error: invalid schema JSON '{}': {}", p.display(), e);
                std::process::exit(1);
            }))
        }
        (None, Some(dir)) => match extract_schema_from_dir(&dir) {
            Ok(schema) => {
                eprintln!(
                    "Extracted schema from {} table(s) in '{}'",
                    schema.len(),
                    dir.display()
                );
                Some(schema)
            }
            Err(e) => {
                eprintln!("Error: schema extraction failed: {e}");
                std::process::exit(1);
            }
        },
        (None, None) => None,
        (Some(_), Some(_)) => {
            eprintln!("Error: --schema and --sql-dir are mutually exclusive");
            std::process::exit(1);
        }
    }
}

fn build_engine(rules_opt: Option<String>) -> RewriteEngine {
    let all_rules = metamorphosis_rules::builtin_rules();

    let registry = if let Some(rules_str) = rules_opt {
        let enabled: std::collections::HashSet<String> =
            rules_str.split(',').map(|s| s.trim().to_string()).collect();
        let filtered: Vec<Box<dyn metamorphosis_core::RewriteRule>> = all_rules
            .into_iter()
            .filter(|r| enabled.contains(r.id()))
            .collect();
        RuleRegistry::new(filtered)
    } else {
        RuleRegistry::new(all_rules)
    };

    RewriteEngine::new(registry)
}

pub(crate) fn load_procedure_variables(
    procedure: Option<PathBuf>,
) -> Option<std::collections::HashSet<String>> {
    let path = procedure?;
    let analysis = provenance::analyze_procedure_file(&path);
    if analysis.variables.is_empty() {
        return None;
    }
    Some(analysis.variables)
}

#[allow(clippy::too_many_arguments)]
fn run_rewrite(
    file: Option<PathBuf>,
    version: Option<&str>,
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
    rules: Option<String>,
    procedure: Option<PathBuf>,
    from_procedure: bool,
    input_format: Option<InputFormat>,
    mybatis: bool,
) {
    let schema = load_schema(schema_path, sql_dir.clone());
    let engine = build_engine(rules);

    if from_procedure {
        let file = file.as_deref().unwrap_or_else(|| {
            eprintln!("Error: procedure mode requires a file argument");
            std::process::exit(1);
        });
        run_rewrite_from_procedure(file, version, schema.as_ref(), &engine);
    } else {
        let resolved_file = file.as_deref();
        let fmt = resolve_input_format(resolved_file, input_format);
        match fmt {
            InputFormat::Csv => {
                let csv_file = match file.as_deref() {
                    Some(p) if p.to_str() != Some("-") => p,
                    _ => {
                        eprintln!("Error: CSV input format requires a file argument");
                        std::process::exit(1);
                    }
                };
                run_rewrite_csv_file(
                    csv_file,
                    version,
                    schema.as_ref(),
                    &engine,
                    procedure,
                    mybatis,
                )
            }
            InputFormat::Sql => {
                let (sql, source_label) = resolve_input(&file);
                run_rewrite_sql(
                    &sql,
                    &source_label,
                    version,
                    schema.as_ref(),
                    &engine,
                    procedure,
                    sql_dir.as_ref(),
                    mybatis,
                )
            }
        }
    }
}

fn run_rewrite_from_procedure(
    file: &Path,
    version: Option<&str>,
    schema: Option<&SchemaMap>,
    engine: &RewriteEngine,
) {
    let analysis = provenance::analyze_procedure_file(file);
    let config = RewriteConfig::default();
    let known_variables = if analysis.variables.is_empty() {
        None
    } else {
        Some(analysis.variables)
    };
    let ctx = RewriteContext {
        version,
        schema,
        config: &config,
        source_file: Some(file.to_str().unwrap_or("unknown")),
        known_variables: known_variables.as_ref(),
        diagnostic_hints: None,
    };

    let items = &analysis.extracted_sql;
    if items.is_empty() {
        println!("-- No SQL statements found in procedure");
        return;
    }

    let mut any_rewritten = false;
    for (i, (stmt, prov)) in items.iter().enumerate() {
        let result = engine.rewrite(&ctx, vec![stmt.clone()]);
        let header = provenance::format_provenance_header(
            i + 1,
            provenance::stmt_type_label(stmt),
            Some(&prov.source_file),
            prov.procedure_name.as_deref(),
            prov.start_line,
            prov.end_line,
            items.len(),
        );

        if result.changed {
            any_rewritten = true;
            println!("{}", header);
            for rewritten in &result.statements {
                println!(
                    "{};",
                    SqlFormatter::new()
                        .pretty_print(true)
                        .format_statement(rewritten)
                );
            }
        }
    }

    if !any_rewritten {
        println!("-- No rewrites applied");
        for (i, (stmt, prov)) in items.iter().enumerate() {
            let header = provenance::format_provenance_header(
                i + 1,
                provenance::stmt_type_label(stmt),
                Some(&prov.source_file),
                prov.procedure_name.as_deref(),
                prov.start_line,
                prov.end_line,
                items.len(),
            );
            println!("{} no matching rule", header);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_rewrite_sql(
    sql: &str,
    source_label: &str,
    version: Option<&str>,
    schema: Option<&SchemaMap>,
    engine: &RewriteEngine,
    procedure: Option<PathBuf>,
    sql_dir: Option<&PathBuf>,
    mybatis: bool,
) {
    let known_variables = load_procedure_variables(procedure);

    let prov_index = sql_dir
        .map(|d| provenance::ProvenanceIndex::build_from_dir(d))
        .unwrap_or_else(provenance::ProvenanceIndex::empty);

    let config = RewriteConfig::default();
    let ctx = RewriteContext {
        version,
        schema,
        config: &config,
        source_file: Some(source_label),
        known_variables: known_variables.as_ref(),
        diagnostic_hints: None,
    };

    let parse_output = Parser::parse_sql_with_options(
        sql,
        ParseOptions {
            preserve_comments: false,
            mybatis_params: mybatis,
        },
    );

    if !parse_output.errors.is_empty() {
        for err in &parse_output.errors {
            eprintln!("Parse warning: {:?}", err);
        }
    }

    let stmt_infos = parse_output.statements;
    if stmt_infos.is_empty() {
        println!("-- No statements to process");
        return;
    }

    let mut any_rewritten = false;
    for (i, si) in stmt_infos.iter().enumerate() {
        let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
        let header = if prov_index.has_entries() {
            provenance::format_stmtinfo_header_with_lookup(
                &prov_index,
                i + 1,
                si,
                Some(source_label),
                stmt_infos.len(),
            )
        } else {
            provenance::format_stmtinfo_header(i + 1, si, Some(source_label), stmt_infos.len())
        };

        if result.changed {
            any_rewritten = true;
            println!("{}", header);
            for rewritten in &result.statements {
                println!(
                    "{};",
                    SqlFormatter::new()
                        .pretty_print(true)
                        .format_statement(rewritten)
                );
            }
        }
    }

    if !any_rewritten {
        println!("-- No rewrites applied");
        if stmt_infos.len() > 1 {
            for (i, si) in stmt_infos.iter().enumerate() {
                let header = if prov_index.has_entries() {
                    provenance::format_stmtinfo_header_with_lookup(
                        &prov_index,
                        i + 1,
                        si,
                        Some(source_label),
                        stmt_infos.len(),
                    )
                } else {
                    provenance::format_stmtinfo_header(
                        i + 1,
                        si,
                        Some(source_label),
                        stmt_infos.len(),
                    )
                };
                println!("{} no matching rule", header);
            }
        }
    }
}

fn run_rewrite_csv_file(
    file: &Path,
    version: Option<&str>,
    schema: Option<&SchemaMap>,
    engine: &RewriteEngine,
    procedure: Option<PathBuf>,
    mybatis: bool,
) {
    let csv_lines = load_csv_sql(file);
    if csv_lines.is_empty() {
        println!("-- No statements to process");
        return;
    }

    let known_variables = load_procedure_variables(procedure);
    let config = RewriteConfig::default();
    let ctx = RewriteContext {
        version,
        schema,
        config: &config,
        source_file: Some(file.to_str().unwrap_or("unknown")),
        known_variables: known_variables.as_ref(),
        diagnostic_hints: None,
    };

    let source_file_str = file.to_str().unwrap_or("unknown");

    let mut parsed: Vec<(usize, StatementInfo)> = Vec::new();
    for (line_num, sql) in &csv_lines {
        let parse_output = Parser::parse_sql_with_options(
            sql,
            ParseOptions {
                preserve_comments: false,
                mybatis_params: mybatis,
            },
        );
        for err in &parse_output.errors {
            eprintln!("CSV line {}: parse warning: {:?}", line_num, err);
        }
        if let Some(si) = parse_output.statements.into_iter().next() {
            parsed.push((*line_num, si));
        }
    }

    if parsed.is_empty() {
        println!("-- No valid statements after parsing CSV");
        return;
    }

    let mut any_rewritten = false;
    for (idx, (_, si)) in parsed.iter().enumerate() {
        let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
        let header = provenance::format_provenance_header(
            idx + 1,
            provenance::stmt_type_label(&si.statement),
            Some(source_file_str),
            None,
            0,
            0,
            parsed.len(),
        );

        if result.changed {
            any_rewritten = true;
            println!("{}", header);
            for rewritten in &result.statements {
                println!(
                    "{};",
                    SqlFormatter::new()
                        .pretty_print(true)
                        .format_statement(rewritten)
                );
            }
        }
    }

    if !any_rewritten {
        println!("-- No rewrites applied");
        if parsed.len() > 1 {
            for (idx, (_, si)) in parsed.iter().enumerate() {
                let header = provenance::format_provenance_header(
                    idx + 1,
                    provenance::stmt_type_label(&si.statement),
                    Some(source_file_str),
                    None,
                    0,
                    0,
                    parsed.len(),
                );
                println!("{} no matching rule", header);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_suggest(
    file: Option<PathBuf>,
    version: Option<&str>,
    schema_path: Option<PathBuf>,
    sql_dir: Option<PathBuf>,
    rules: Option<String>,
    output: OutputFormat,
    procedure: Option<PathBuf>,
    from_procedure: bool,
    input_format: Option<InputFormat>,
    mybatis: bool,
) {
    let schema = load_schema(schema_path, sql_dir.clone());
    let engine = build_engine(rules);

    if from_procedure {
        let file = file.as_deref().unwrap_or_else(|| {
            eprintln!("Error: procedure mode requires a file argument");
            std::process::exit(1);
        });
        run_suggest_from_procedure(file, version, schema.as_ref(), &engine, output);
    } else {
        let resolved_file = file.as_deref();
        let fmt = resolve_input_format(resolved_file, input_format);
        match fmt {
            InputFormat::Csv => {
                let csv_file = match file.as_deref() {
                    Some(p) if p.to_str() != Some("-") => p,
                    _ => {
                        eprintln!("Error: CSV input format requires a file argument");
                        std::process::exit(1);
                    }
                };
                run_suggest_csv_file(
                    csv_file,
                    version,
                    schema.as_ref(),
                    &engine,
                    output,
                    procedure,
                    mybatis,
                )
            }
            InputFormat::Sql => {
                let (sql, source_label) = resolve_input(&file);
                run_suggest_sql(
                    &sql,
                    &source_label,
                    version,
                    schema.as_ref(),
                    &engine,
                    output,
                    procedure,
                    sql_dir.as_ref(),
                    mybatis,
                )
            }
        }
    }
}

fn run_show_rules() {
    use metamorphosis_core::RuleCategory;
    use metamorphosis_core::SafetyLevel;

    let rules = metamorphosis_rules::builtin_rules();
    println!("{} built-in rules:\n", rules.len());

    let safety_label = |level: &SafetyLevel| -> &'static str {
        match level {
            SafetyLevel::Safe => "Safe",
            SafetyLevel::Conditional => "Conditional",
            SafetyLevel::Manual => "Manual",
            _ => "Unknown",
        }
    };

    let cat_label = |cat: &RuleCategory| -> &'static str {
        match cat {
            RuleCategory::Performance => "perf",
            RuleCategory::DataQuality => "quality",
            RuleCategory::Style => "style",
            RuleCategory::Semantic => "semantic",
            RuleCategory::Safety => "safety",
            _ => "other",
        }
    };

    let bold = ansi(BOLD);
    let dim = ansi(DIM);
    let reset = ansi(RESET);

    for (i, rule) in rules.iter().enumerate() {
        let cat = cat_label(&rule.category());
        let sl = safety_label(&rule.safety_level());
        let sc = color_for_safety(&rule.safety_level());

        println!("  {bold}{}{reset} {bold}{}{reset}", i + 1, rule.id());
        println!("    {}", rule.description());
        println!(
            "    {dim}category:{reset} {bold}{cat}{reset}  {dim}safety:{reset} {}{sl}{reset}",
            ansi(sc)
        );
        println!();
    }
}

fn color_for_safety(level: &metamorphosis_core::SafetyLevel) -> &'static str {
    use metamorphosis_core::SafetyLevel;
    match level {
        SafetyLevel::Safe => GREEN,
        SafetyLevel::Conditional => YELLOW,
        SafetyLevel::Manual => RED,
        _ => DIM,
    }
}

fn run_suggest_from_procedure(
    file: &Path,
    version: Option<&str>,
    schema: Option<&SchemaMap>,
    engine: &RewriteEngine,
    output: OutputFormat,
) {
    let analysis = provenance::analyze_procedure_file(file);
    let config = RewriteConfig::default();
    let known_variables = if analysis.variables.is_empty() {
        None
    } else {
        Some(analysis.variables)
    };
    let ctx = RewriteContext {
        version,
        schema,
        config: &config,
        source_file: Some(file.to_str().unwrap_or("unknown")),
        known_variables: known_variables.as_ref(),
        diagnostic_hints: None,
    };

    let items = &analysis.extracted_sql;
    if items.is_empty() {
        println!("No SQL statements found in procedure.");
        return;
    }

    match output {
        OutputFormat::Json => {
            let stmts: Vec<_> = items.iter().map(|(s, _)| s.clone()).collect();
            let result = engine.rewrite(&ctx, stmts);
            let suggestions_json = serde_json::to_string_pretty(&result.suggestions)
                .expect("Failed to serialize suggestions");
            println!("{}", suggestions_json);
        }
        OutputFormat::Text => {
            for (i, (stmt, prov)) in items.iter().enumerate() {
                let result = engine.rewrite(&ctx, vec![stmt.clone()]);
                let header = provenance::format_provenance_header(
                    i + 1,
                    provenance::stmt_type_label(stmt),
                    Some(&prov.source_file),
                    prov.procedure_name.as_deref(),
                    prov.start_line,
                    prov.end_line,
                    items.len(),
                );
                println!("{}", header);

                if !result.suggestions.is_empty() {
                    for s in &result.suggestions {
                        print_text_suggestion(s);
                    }
                    print_match_failures(&result.match_failures);
                } else {
                    println!("No suggestions generated.");
                    print_match_failures(&result.match_failures);
                }
            }
        }
        OutputFormat::Tsv => {
            for (i, (stmt, _prov)) in items.iter().enumerate() {
                let result = engine.rewrite(&ctx, vec![stmt.clone()]);
                if i > 0 && !result.suggestions.is_empty() {
                    println!();
                }
                for s in &result.suggestions {
                    print_tsv_suggestion(s);
                }
            }
        }
        OutputFormat::Csv => {
            let all_rule_ids: Vec<&str> = metamorphosis_rules::builtin_rules()
                .iter()
                .map(|r| r.id())
                .collect();
            let mut header = vec!["original_sql".to_string()];
            header.extend(all_rule_ids.iter().map(|s| s.to_string()));
            println!(
                "{}",
                header
                    .iter()
                    .map(|h| csv_escape(h))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            for (stmt, _prov) in items.iter() {
                let result = engine.rewrite(&ctx, vec![stmt.clone()]);
                let mut probes = std::collections::HashMap::new();
                for s in &result.suggestions {
                    if let RewriteAction::Generate { ref stmt, .. } = s.action {
                        probes.insert(s.rule_id.as_str(), compress_sql(stmt));
                    }
                }
                let original_sql = compress_sql(stmt);
                let mut row = vec![csv_escape(&original_sql)];
                for rid in &all_rule_ids {
                    row.push(probes.get(*rid).map(|s| csv_escape(s)).unwrap_or_default());
                }
                println!("{}", row.join(","));
            }
        }
        OutputFormat::SqlOnly => {
            for (stmt, _prov) in items.iter() {
                let result = engine.rewrite(&ctx, vec![stmt.clone()]);
                for s in &result.suggestions {
                    print_sql_only_suggestion(s);
                }
            }
        }
    }
}

const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const RESET: &str = "\x1b[0m";

use std::io::IsTerminal;

fn ansi(code: &str) -> &str {
    if std::io::stdout().is_terminal() {
        code
    } else {
        ""
    }
}

fn color_for_confidence(c: &metamorphosis_core::Confidence) -> &'static str {
    use metamorphosis_core::Confidence;
    match c {
        Confidence::High => GREEN,
        Confidence::Medium => YELLOW,
        Confidence::Low => RED,
        _ => DIM,
    }
}

fn csv_escape(s: &str) -> String {
    let needs_quoting = s.contains(',') || s.contains('"') || s.contains('\n');
    if needs_quoting {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn compress_sql(stmt: &ogsql_parser::ast::Statement) -> String {
    SqlFormatter::new()
        .pretty_print(false)
        .format_statement(stmt)
        .replace(['\n', '\t'], " ")
}

fn print_text_suggestion(s: &metamorphosis_core::Suggestion) {
    if let RewriteAction::Generate {
        ref stmt,
        ref purpose,
        ref confidence,
    } = s.action
    {
        let conf_color = color_for_confidence(confidence);
        println!(
            "{}[{}]{}  {}{:?}{}",
            ansi(BOLD),
            s.rule_id,
            ansi(RESET),
            ansi(conf_color),
            confidence,
            ansi(RESET)
        );
        println!("{}  {}{}", ansi(DIM), s.rule_description, ansi(RESET));
        println!("{}  ────────── PROBE ──────────{}", ansi(DIM), ansi(RESET));
        for line in purpose.lines() {
            println!("  -- {}", line);
        }
        let sql = SqlFormatter::new()
            .pretty_print(true)
            .format_statement(stmt);
        for line in sql.lines() {
            println!("  {line}");
        }
        println!("{}  ────────────────────────────{}", ansi(DIM), ansi(RESET));
        println!();
    }
}

fn print_match_failures(failures: &[metamorphosis_core::MatchFailure]) {
    if failures.is_empty() {
        return;
    }
    println!("{}  Rule match report:{}", ansi(DIM), ansi(RESET));
    for f in failures {
        println!(
            "  {}  [✗] {}{}{}",
            ansi(DIM),
            ansi(BOLD),
            f.rule_id,
            ansi(RESET)
        );
        println!("      {}{}{}", ansi(DIM), f.reason, ansi(RESET));
    }
}

fn print_tsv_suggestion(s: &metamorphosis_core::Suggestion) {
    if let RewriteAction::Generate {
        ref stmt,
        ref purpose,
        ref confidence,
    } = s.action
    {
        let confidence_str = format!("{:?}", confidence);
        let sql = SqlFormatter::new()
            .pretty_print(false)
            .format_statement(stmt);
        let sql_oneline = sql.replace('\n', " ");
        println!(
            "{}\t{}\t{}\t{};",
            s.rule_id, confidence_str, purpose, sql_oneline
        );
    }
}

fn print_sql_only_suggestion(s: &metamorphosis_core::Suggestion) {
    if let RewriteAction::Generate { ref stmt, .. } = s.action {
        println!(
            "{};",
            SqlFormatter::new()
                .pretty_print(true)
                .format_statement(stmt)
        );
        println!();
    }
}

#[allow(clippy::too_many_arguments)]
fn run_suggest_sql(
    sql: &str,
    source_label: &str,
    version: Option<&str>,
    schema: Option<&SchemaMap>,
    engine: &RewriteEngine,
    output: OutputFormat,
    procedure: Option<PathBuf>,
    sql_dir: Option<&PathBuf>,
    mybatis: bool,
) {
    let known_variables = load_procedure_variables(procedure);

    let prov_index = sql_dir
        .map(|d| provenance::ProvenanceIndex::build_from_dir(d))
        .unwrap_or_else(provenance::ProvenanceIndex::empty);

    let config = RewriteConfig::default();
    let ctx = RewriteContext {
        version,
        schema,
        config: &config,
        source_file: Some(source_label),
        known_variables: known_variables.as_ref(),
        diagnostic_hints: None,
    };

    let parse_output = Parser::parse_sql_with_options(
        sql,
        ParseOptions {
            preserve_comments: false,
            mybatis_params: mybatis,
        },
    );

    if !parse_output.errors.is_empty() {
        for err in &parse_output.errors {
            eprintln!("Parse warning: {:?}", err);
        }
    }

    let stmt_infos: Vec<StatementInfo> = parse_output.statements;
    if stmt_infos.is_empty() {
        println!("No statements to process.");
        return;
    }

    match output {
        OutputFormat::Json => {
            let stmts: Vec<_> = stmt_infos.iter().map(|si| si.statement.clone()).collect();
            let result = engine.rewrite(&ctx, stmts);
            let suggestions_json = serde_json::to_string_pretty(&result.suggestions)
                .expect("Failed to serialize suggestions");
            println!("{}", suggestions_json);
        }
        OutputFormat::Text => {
            for (i, si) in stmt_infos.iter().enumerate() {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                let header = if prov_index.has_entries() {
                    provenance::format_stmtinfo_header_with_lookup(
                        &prov_index,
                        i + 1,
                        si,
                        Some(source_label),
                        stmt_infos.len(),
                    )
                } else {
                    provenance::format_stmtinfo_header(
                        i + 1,
                        si,
                        Some(source_label),
                        stmt_infos.len(),
                    )
                };
                println!("{}", header);

                if !result.suggestions.is_empty() {
                    for s in &result.suggestions {
                        print_text_suggestion(s);
                    }
                    print_match_failures(&result.match_failures);
                } else {
                    println!("No suggestions generated.");
                    print_match_failures(&result.match_failures);
                }
            }
        }
        OutputFormat::Tsv => {
            for (i, si) in stmt_infos.iter().enumerate() {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                if i > 0 && !result.suggestions.is_empty() {
                    println!();
                }
                for s in &result.suggestions {
                    print_tsv_suggestion(s);
                }
            }
        }
        OutputFormat::Csv => {
            let all_rule_ids: Vec<&str> = metamorphosis_rules::builtin_rules()
                .iter()
                .map(|r| r.id())
                .collect();
            let mut header = vec!["original_sql".to_string()];
            header.extend(all_rule_ids.iter().map(|s| s.to_string()));
            println!(
                "{}",
                header
                    .iter()
                    .map(|h| csv_escape(h))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            for si in stmt_infos.iter() {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                let mut probes = std::collections::HashMap::new();
                for s in &result.suggestions {
                    if let RewriteAction::Generate { ref stmt, .. } = s.action {
                        probes.insert(s.rule_id.as_str(), compress_sql(stmt));
                    }
                }
                let original_sql = si.sql_text.replace(['\n', '\t'], " ");
                let mut row = vec![csv_escape(&original_sql)];
                for rid in &all_rule_ids {
                    row.push(probes.get(*rid).map(|s| csv_escape(s)).unwrap_or_default());
                }
                println!("{}", row.join(","));
            }
        }
        OutputFormat::SqlOnly => {
            for si in stmt_infos.iter() {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                for s in &result.suggestions {
                    print_sql_only_suggestion(s);
                }
            }
        }
    }
}

fn run_suggest_csv_file(
    file: &Path,
    version: Option<&str>,
    schema: Option<&SchemaMap>,
    engine: &RewriteEngine,
    output: OutputFormat,
    procedure: Option<PathBuf>,
    mybatis: bool,
) {
    let csv_lines = load_csv_sql(file);
    if csv_lines.is_empty() {
        println!("No statements to process.");
        return;
    }

    let known_variables = load_procedure_variables(procedure);
    let config = RewriteConfig::default();
    let ctx = RewriteContext {
        version,
        schema,
        config: &config,
        source_file: Some(file.to_str().unwrap_or("unknown")),
        known_variables: known_variables.as_ref(),
        diagnostic_hints: None,
    };

    let source_file_str = file.to_str().unwrap_or("unknown");

    let mut parsed: Vec<(usize, StatementInfo, String)> = Vec::new();
    for (line_num, sql) in &csv_lines {
        let raw_sql = sql.clone();
        let parse_output = Parser::parse_sql_with_options(
            sql,
            ParseOptions {
                preserve_comments: false,
                mybatis_params: mybatis,
            },
        );
        for err in &parse_output.errors {
            eprintln!("CSV line {}: parse warning: {:?}", line_num, err);
        }
        if let Some(si) = parse_output.statements.into_iter().next() {
            parsed.push((*line_num, si, raw_sql));
        }
    }

    if parsed.is_empty() {
        println!("No valid statements after parsing CSV.");
        return;
    }

    match output {
        OutputFormat::Json => {
            let stmts: Vec<_> = parsed
                .iter()
                .map(|(_, si, _raw)| si.statement.clone())
                .collect();
            let result = engine.rewrite(&ctx, stmts);
            let suggestions_json = serde_json::to_string_pretty(&result.suggestions)
                .expect("Failed to serialize suggestions");
            println!("{}", suggestions_json);
        }
        OutputFormat::Text => {
            for (idx, (_, si, _raw)) in parsed.iter().enumerate() {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                let header = provenance::format_provenance_header(
                    idx + 1,
                    provenance::stmt_type_label(&si.statement),
                    Some(source_file_str),
                    None,
                    0,
                    0,
                    parsed.len(),
                );
                println!("{}", header);

                if !result.suggestions.is_empty() {
                    for s in &result.suggestions {
                        print_text_suggestion(s);
                    }
                    print_match_failures(&result.match_failures);
                } else {
                    println!("No suggestions generated.");
                    print_match_failures(&result.match_failures);
                }
            }
        }
        OutputFormat::Tsv => {
            for (i, (_, si, _raw)) in parsed.iter().enumerate() {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                if i > 0 && !result.suggestions.is_empty() {
                    println!();
                }
                for s in &result.suggestions {
                    print_tsv_suggestion(s);
                }
            }
        }
        OutputFormat::Csv => {
            let all_rule_ids: Vec<&str> = metamorphosis_rules::builtin_rules()
                .iter()
                .map(|r| r.id())
                .collect();
            let mut header = vec!["original_sql".to_string()];
            header.extend(all_rule_ids.iter().map(|s| s.to_string()));
            println!(
                "{}",
                header
                    .iter()
                    .map(|h| csv_escape(h))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            for (_, si, raw_sql) in &parsed {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                let mut probes = std::collections::HashMap::new();
                for s in &result.suggestions {
                    if let RewriteAction::Generate { ref stmt, .. } = s.action {
                        probes.insert(s.rule_id.as_str(), compress_sql(stmt));
                    }
                }
                let original_sql = if si.sql_text.is_empty() {
                    raw_sql.replace(['\n', '\t'], " ")
                } else {
                    si.sql_text.replace(['\n', '\t'], " ")
                };
                let mut row = vec![csv_escape(&original_sql)];
                for rid in &all_rule_ids {
                    row.push(probes.get(*rid).map(|s| csv_escape(s)).unwrap_or_default());
                }
                println!("{}", row.join(","));
            }
        }
        OutputFormat::SqlOnly => {
            for (_, si, _raw) in &parsed {
                let result = engine.rewrite(&ctx, vec![si.statement.clone()]);
                for s in &result.suggestions {
                    print_sql_only_suggestion(s);
                }
            }
        }
    }
}
