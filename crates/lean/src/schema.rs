//! Ordered schema for the Lean emitter.
//!
//! Unlike `ogsql_parser::analyzer::schema::SchemaMap` (a `HashMap` that loses
//! CREATE TABLE column order), the Lean emitter needs the *declared column
//! order* — `SELECT *` expansion and row indexing are order-sensitive. This
//! module extracts an ordered schema straight from parsed `CREATE TABLE`
//! statements, keeping `crates/lean` free of any `metamorphosis-qed` (and
//! therefore Z3) dependency.

use ogsql_parser::ast::{DataType, Statement};

/// A column in declared order.
#[derive(Debug, Clone, PartialEq)]
pub struct LeanColumn {
    pub name: String,
    pub data_type: DataType,
    /// Declared NOT NULL (or PRIMARY KEY, which implies it).
    pub not_null: bool,
}

/// A table with its columns in declared order.
#[derive(Debug, Clone, PartialEq)]
pub struct LeanTable {
    /// Lowercase table name.
    pub name: String,
    pub columns: Vec<LeanColumn>,
}

impl LeanTable {
    /// 0-based index of a column (case-insensitive).
    pub fn column_index(&self, name: &str) -> Option<usize> {
        let lower = name.to_lowercase();
        self.columns.iter().position(|c| c.name == lower)
    }

    /// Whether the column at `idx` is an integer-family type.
    pub fn is_int_column(&self, idx: usize) -> bool {
        self.columns
            .get(idx)
            .is_some_and(|c| is_int_family(&c.data_type))
    }
}

/// Ordered schema: table name (lowercase) → table, in first-declared order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LeanSchema {
    pub tables: Vec<LeanTable>,
}

impl LeanSchema {
    /// Look up a table by name, mirroring `RichSchema::find_table` resolution
    /// (exact lowercase match, then unambiguous `schema.table` suffix match).
    pub fn find_table(&self, name: &str) -> Option<&LeanTable> {
        let lower = name.to_lowercase();
        if let Some(t) = self.tables.iter().find(|t| t.name == lower) {
            return Some(t);
        }
        if !lower.contains('.') {
            let suffix = format!(".{lower}");
            let matches: Vec<&LeanTable> = self
                .tables
                .iter()
                .filter(|t| t.name.ends_with(&suffix))
                .collect();
            if matches.len() == 1 {
                return Some(matches[0]);
            }
        }
        None
    }
}

/// Whether a SQL type behaves as an integer under the emitter's model
/// (numeric comparisons are defined only for `Dom.int` cells).
pub fn is_int_family(dt: &DataType) -> bool {
    matches!(
        dt,
        DataType::TinyInt(_)
            | DataType::SmallInt(_)
            | DataType::Integer(_)
            | DataType::BigInt(_)
            | DataType::Serial
            | DataType::SmallSerial
            | DataType::BigSerial
    )
}

/// Extract the ordered schema from parsed DDL statements (`CREATE TABLE`).
pub fn extract_schema(stmts: &[Statement]) -> LeanSchema {
    let mut tables: Vec<LeanTable> = Vec::new();
    for stmt in stmts {
        if let Statement::CreateTable(ct) = stmt {
            let name = ct
                .name
                .iter()
                .map(|i| i.value.to_lowercase())
                .collect::<Vec<_>>()
                .join(".");
            let columns = ct
                .columns
                .iter()
                .map(|c| LeanColumn {
                    name: c.name.to_lowercase(),
                    data_type: c.data_type.clone(),
                    not_null: c.constraints.iter().any(|con| {
                        matches!(
                            con,
                            ogsql_parser::ast::ColumnConstraint::NotNull
                                | ogsql_parser::ast::ColumnConstraint::PrimaryKey
                        )
                    }),
                })
                .collect();
            // Later declarations of the same table win (mirrors HashMap insert).
            if let Some(existing) = tables.iter_mut().find(|t| t.name == name) {
                existing.columns = columns;
            } else {
                tables.push(LeanTable { name, columns });
            }
        }
    }
    LeanSchema { tables }
}
