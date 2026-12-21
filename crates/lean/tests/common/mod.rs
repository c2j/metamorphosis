//! Shared case definitions for the case-matrix and benchmark tests.
//! The case list is the single source of truth: the case-matrix test asserts
//! verdicts against it; the benchmark replays the same list on all engines.

use metamorphosis_lean::{extract_schema, LeanSchema};
use ogsql_parser::{ParseOptions, Parser};

#[derive(Debug, Clone, PartialEq)]
pub enum Expected {
    /// Kernel-checked proof.
    Proven,
    /// Refused with a named reason (substring match on the message).
    Unsupported(&'static str),
    /// Lowered but no proof strategy (substring match on the reason).
    NoProofStrategy(&'static str),
}

// `#[allow(dead_code)]` below is load-bearing: common/ is compiled once per
// test target and each harness uses a different subset of the helpers, so
// some items are dead in some compilations but used in others.
#[allow(dead_code)]
pub struct CaseDef {
    pub id: &'static str,
    pub rule: &'static str,
    pub schema: &'static str,
    pub original: &'static str,
    pub rewritten: &'static str,
    pub expected: Expected,
}

pub fn parse_one(sql: &str) -> ogsql_parser::ast::Statement {
    let out = Parser::parse_sql_with_options(
        sql,
        ParseOptions {
            preserve_comments: false,
            mybatis_params: false,
        },
    );
    assert!(
        out.errors.is_empty(),
        "case parse errors in {sql}: {:?}",
        out.errors
    );
    assert_eq!(
        out.statements.len(),
        1,
        "expected exactly one statement: {sql}"
    );
    out.statements.into_iter().next().unwrap().statement
}

#[allow(dead_code)] // used by case_matrix only; dead in the benchmark binary
pub fn schema_of(ddl: &str) -> LeanSchema {
    let (infos, errors) = Parser::parse_sql(ddl);
    assert!(
        errors.is_empty(),
        "schema parse errors in {ddl}: {errors:?}"
    );
    let stmts: Vec<_> = infos.into_iter().map(|si| si.statement).collect();
    extract_schema(&stmts)
}

pub const USERS3: &str =
    "CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100), email VARCHAR(200));";
pub const PRODUCTS2: &str = "CREATE TABLE products (id INTEGER PRIMARY KEY, price INTEGER);";
pub const ORDERS_USERS: &str = "CREATE TABLE orders (id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL, amount INTEGER NOT NULL); CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(100));";
pub const ORDERS_USERS_NULLABLE: &str = "CREATE TABLE orders (id INTEGER, user_id INTEGER, amount INTEGER); CREATE TABLE users (id INTEGER, name VARCHAR(100));";
/// Outer keys nullable, inner key NOT NULL — isolates the outer-null refusal
/// (the combined-nullable schema always trips the inner-key check first).
pub const ORDERS_NULLABLE_USERS_STRICT: &str = "CREATE TABLE orders (id INTEGER, user_id INTEGER, amount INTEGER); CREATE TABLE users (id INTEGER NOT NULL, name VARCHAR(100));";

pub fn cases() -> Vec<CaseDef> {
    let mut v: Vec<CaseDef> = Vec::new();
    macro_rules! push {
        ($id:expr, $rule:expr, $schema:expr, $o:expr, $r:expr, $e:expr) => {
            v.push(CaseDef {
                id: $id,
                rule: $rule,
                schema: $schema,
                original: $o,
                rewritten: $r,
                expected: $e,
            });
        };
    }

    // ── nvl-to-case (5 proven, 2 premise/shape refusals, 2 OOS) ──────────
    push!(
        "nvl_pos_basic",
        "nvl-to-case",
        USERS3,
        "SELECT id, NVL(name, 'unknown') FROM users",
        "SELECT id, CASE WHEN name IS NULL THEN 'unknown' ELSE name END FROM users",
        Expected::Proven
    );
    push!(
        "nvl_pos_3col",
        "nvl-to-case",
        USERS3,
        "SELECT id, name, NVL(email, 'none') FROM users",
        "SELECT id, name, CASE WHEN email IS NULL THEN 'none' ELSE email END FROM users",
        Expected::Proven
    );
    push!(
        "nvl_pos_numcol",
        "nvl-to-case",
        PRODUCTS2,
        "SELECT id, NVL(price, 0) FROM products",
        "SELECT id, CASE WHEN price IS NULL THEN 0 ELSE price END FROM products",
        Expected::Proven
    );
    push!(
        "nvl_pos_where",
        "nvl-to-case",
        USERS3,
        "SELECT id, NVL(name, 'x') FROM users WHERE id = 1",
        "SELECT id, CASE WHEN name IS NULL THEN 'x' ELSE name END FROM users WHERE id = 1",
        Expected::Proven
    );
    push!("nvl_pos_multi", "nvl-to-case", USERS3,
        "SELECT NVL(name, 'a'), NVL(email, 'b') FROM users",
        "SELECT CASE WHEN name IS NULL THEN 'a' ELSE name END, CASE WHEN email IS NULL THEN 'b' ELSE email END FROM users",
        Expected::Proven);
    push!(
        "nvl_neg_flip",
        "nvl-to-case",
        USERS3,
        "SELECT id, NVL(name, 'unknown') FROM users",
        "SELECT id, CASE WHEN name IS NULL THEN name ELSE 'unknown' END FROM users",
        Expected::NoProofStrategy("target pair is not an NVL/CASE rewrite of the proven shape")
    );
    push!(
        "nvl_neg_where_only",
        "nvl-to-case",
        USERS3,
        "SELECT id FROM users WHERE NVL(name, 'x') = 'x'",
        "SELECT id FROM users WHERE name = 'x'",
        Expected::NoProofStrategy("pair does not match the proven form")
    );
    push!(
        "nvl_oos_subquery",
        "nvl-to-case",
        USERS3,
        "SELECT id, NVL(name, 'x') FROM users WHERE EXISTS (SELECT 1 FROM products)",
        "SELECT id, NVL(name, 'x') FROM users",
        Expected::Unsupported("out of slice")
    );
    push!(
        "nvl_oos_agg",
        "nvl-to-case",
        PRODUCTS2,
        "SELECT NVL(price, 0) FROM products GROUP BY price",
        "SELECT NVL(price, 0) FROM products",
        Expected::Unsupported("GROUP BY")
    );

    // ── between-to-eq ────────────────────────────────────────────────────
    push!(
        "btw_pos_basic",
        "between-to-eq",
        PRODUCTS2,
        "SELECT id, price FROM products WHERE price BETWEEN 100 AND 100",
        "SELECT id, price FROM products WHERE price = 100",
        Expected::Proven
    );
    push!(
        "btw_pos_id",
        "between-to-eq",
        PRODUCTS2,
        "SELECT id FROM products WHERE id BETWEEN 5 AND 5",
        "SELECT id FROM products WHERE id = 5",
        Expected::Proven
    );
    push!(
        "btw_neg_where_and",
        "between-to-eq",
        PRODUCTS2,
        "SELECT id, price FROM products WHERE price BETWEEN 7 AND 7 AND id = 1",
        "SELECT id, price FROM products WHERE price = 7 AND id = 1",
        Expected::NoProofStrategy("pair does not match the proven form")
    );
    push!(
        "btw_neg_star",
        "between-to-eq",
        PRODUCTS2,
        "SELECT * FROM products WHERE price BETWEEN 9 AND 9",
        "SELECT * FROM products WHERE price = 9",
        Expected::NoProofStrategy("pair does not match the proven form")
    );
    push!(
        "btw_pos_bigvals",
        "between-to-eq",
        PRODUCTS2,
        "SELECT id, price FROM products WHERE price BETWEEN 123456 AND 123456",
        "SELECT id, price FROM products WHERE price = 123456",
        Expected::Proven
    );
    push!(
        "btw_neg_varchar",
        "between-to-eq",
        USERS3,
        "SELECT id, name FROM users WHERE name BETWEEN 'a' AND 'a'",
        "SELECT id, name FROM users WHERE name = 'a'",
        Expected::NoProofStrategy("BETWEEN subject must be an INTEGER column")
    );
    push!(
        "btw_neg_diff_bounds",
        "between-to-eq",
        PRODUCTS2,
        "SELECT id, price FROM products WHERE price BETWEEN 100 AND 200",
        "SELECT id, price FROM products WHERE price = 100",
        Expected::NoProofStrategy("pair does not match the proven form")
    );
    push!("btw_oos_subquery", "between-to-eq", PRODUCTS2,
        "SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 AND id IN (SELECT id FROM products)",
        "SELECT id, price FROM products WHERE price = 100",
        Expected::Unsupported("out of slice"));
    push!(
        "btw_oos_order",
        "between-to-eq",
        PRODUCTS2,
        "SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 ORDER BY price",
        "SELECT id, price FROM products WHERE price = 100 ORDER BY price",
        Expected::Unsupported("ORDER BY")
    );

    // ── eliminate-select-star ────────────────────────────────────────────
    push!(
        "star_pos_basic",
        "eliminate-select-star",
        USERS3,
        "SELECT * FROM users WHERE id = 1",
        "SELECT id, name, email FROM users WHERE id = 1",
        Expected::Proven
    );
    push!(
        "star_pos_bare",
        "eliminate-select-star",
        USERS3,
        "SELECT * FROM users",
        "SELECT id, name, email FROM users",
        Expected::Proven
    );
    push!(
        "star_pos_products",
        "eliminate-select-star",
        PRODUCTS2,
        "SELECT * FROM products WHERE price = 1",
        "SELECT id, price FROM products WHERE price = 1",
        Expected::Proven
    );
    push!(
        "star_pos_two_col_schema",
        "eliminate-select-star",
        PRODUCTS2,
        "SELECT * FROM products",
        "SELECT id, price FROM products",
        Expected::Proven
    );
    push!(
        "star_pos_where_nvl",
        "eliminate-select-star",
        USERS3,
        "SELECT * FROM users WHERE NVL(name, 'x') = 'x'",
        "SELECT id, name, email FROM users WHERE NVL(name, 'x') = 'x'",
        Expected::Proven
    );
    push!(
        "star_neg_missing_col",
        "eliminate-select-star",
        PRODUCTS2,
        "SELECT * FROM users WHERE id = 1",
        "SELECT id, name FROM users WHERE id = 1",
        Expected::Unsupported("not found in schema")
    );
    push!(
        "star_neg_wrong_order",
        "eliminate-select-star",
        USERS3,
        "SELECT * FROM users WHERE id = 1",
        "SELECT name, id, email FROM users WHERE id = 1",
        Expected::NoProofStrategy("pair does not match the proven form")
    );
    push!(
        "star_oos_join",
        "eliminate-select-star",
        USERS3,
        "SELECT * FROM users, products",
        "SELECT id, name, email FROM users",
        Expected::Unsupported("comma-separated FROM")
    );
    push!(
        "star_oos_agg",
        "eliminate-select-star",
        PRODUCTS2,
        "SELECT * FROM products GROUP BY id",
        "SELECT id, price FROM products GROUP BY id",
        Expected::Unsupported("GROUP BY")
    );

    // ── or-to-union-all (set semantics) ──────────────────────────────────
    push!(
        "oru_pos_basic",
        "or-to-union-all",
        USERS3,
        "SELECT id, name FROM users WHERE id = 1 OR id = 2",
        "SELECT id, name FROM users WHERE id = 1 UNION ALL SELECT id, name FROM users WHERE id = 2",
        Expected::Proven
    );
    push!(
        "oru_pos_le",
        "or-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products WHERE id = 1 OR id <= 2",
        "SELECT id FROM products WHERE id = 1 UNION ALL SELECT id FROM products WHERE id <= 2",
        Expected::Proven
    );
    push!("oru_pos_between", "or-to-union-all", PRODUCTS2,
        "SELECT id, price FROM products WHERE price = 1 OR price BETWEEN 5 AND 5",
        "SELECT id, price FROM products WHERE price = 1 UNION ALL SELECT id, price FROM products WHERE price BETWEEN 5 AND 5",
        Expected::Proven);
    push!("oru_pos_3col", "or-to-union-all", USERS3,
        "SELECT id, name, email FROM users WHERE id = 1 OR id = 3",
        "SELECT id, name, email FROM users WHERE id = 1 UNION ALL SELECT id, name, email FROM users WHERE id = 3",
        Expected::Proven);
    push!("oru_pos_and_operand", "or-to-union-all", USERS3,
        "SELECT id FROM users WHERE id = 1 OR (id = 2 AND name = 'x')",
        "SELECT id FROM users WHERE id = 1 UNION ALL SELECT id FROM users WHERE (id = 2 AND name = 'x')",
        Expected::Proven);
    push!(
        "oru_neg_branch_diff",
        "or-to-union-all",
        USERS3,
        "SELECT id FROM users WHERE id = 1 OR id = 2",
        "SELECT id FROM users WHERE id = 1 UNION ALL SELECT id FROM users WHERE id = 3",
        Expected::NoProofStrategy("branch filters do not match the OR operands")
    );
    push!(
        "oru_neg_targets_diff",
        "or-to-union-all",
        USERS3,
        "SELECT id FROM users WHERE id = 1 OR id = 2",
        "SELECT id, name FROM users WHERE id = 1 UNION ALL SELECT id, name FROM users WHERE id = 2",
        Expected::NoProofStrategy("branch targets/bases differ from the original")
    );
    push!(
        "oru_oos_agg",
        "or-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products WHERE id = 1 OR id = 2 GROUP BY id",
        "SELECT id FROM products WHERE id = 1 UNION ALL SELECT id FROM products WHERE id = 2",
        Expected::Unsupported("GROUP BY")
    );
    push!(
        "oru_oos_subq",
        "or-to-union-all",
        USERS3,
        "SELECT id FROM users WHERE id = 1 OR id IN (SELECT id FROM users)",
        "SELECT id FROM users WHERE id = 1 UNION ALL SELECT id FROM users WHERE id = 2",
        Expected::Unsupported("out of slice")
    );

    // ── union-to-union-all (set semantics; branch-overlap → refused) ─────
    push!(
        "uua_pos_basic",
        "union-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products WHERE id = 1 UNION SELECT id FROM products WHERE id = 2",
        "SELECT id FROM products WHERE id = 1 UNION ALL SELECT id FROM products WHERE id = 2",
        Expected::Proven
    );
    push!("uua_pos_two_col", "union-to-union-all", PRODUCTS2,
        "SELECT id, price FROM products WHERE price = 1 UNION SELECT id, price FROM products WHERE price = 2",
        "SELECT id, price FROM products WHERE price = 1 UNION ALL SELECT id, price FROM products WHERE price = 2",
        Expected::Proven);
    push!("uua_pos_filters", "union-to-union-all", PRODUCTS2,
        "SELECT id FROM products WHERE price <= 1 UNION SELECT id FROM products WHERE price >= 9",
        "SELECT id FROM products WHERE price <= 1 UNION ALL SELECT id FROM products WHERE price >= 9",
        Expected::Proven);
    push!(
        "uua_pos_no_filter",
        "union-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products UNION SELECT id FROM products",
        "SELECT id FROM products UNION ALL SELECT id FROM products",
        Expected::Proven
    );
    push!("uua_pos_and_filters", "union-to-union-all", PRODUCTS2,
        "SELECT id FROM products WHERE price = 1 AND id = 1 UNION SELECT id FROM products WHERE price = 2 AND id = 2",
        "SELECT id FROM products WHERE price = 1 AND id = 1 UNION ALL SELECT id FROM products WHERE price = 2 AND id = 2",
        Expected::Proven);
    push!("uua_oos_width_mismatch", "union-to-union-all", PRODUCTS2,
        "SELECT id FROM products WHERE price = 1 UNION SELECT id, price FROM products WHERE price = 2",
        "SELECT id FROM products WHERE price = 1 UNION ALL SELECT id, price FROM products WHERE price = 2",
        Expected::Unsupported("UNION branch width mismatch"));
    push!(
        "uua_neg_branch_diff",
        "union-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products WHERE price = 1 UNION SELECT id FROM products WHERE price = 2",
        "SELECT id FROM products WHERE price = 1 UNION ALL SELECT id FROM products WHERE price = 3",
        Expected::NoProofStrategy("UNION branches differ")
    );
    push!(
        "uua_neg_not_union",
        "union-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products WHERE price = 1",
        "SELECT id FROM products WHERE price = 1 UNION ALL SELECT id FROM products WHERE price = 2",
        Expected::NoProofStrategy("original side is not a UNION")
    );
    push!(
        "uua_oos_intersect",
        "union-to-union-all",
        PRODUCTS2,
        "SELECT id FROM products INTERSECT SELECT id FROM products",
        "SELECT id FROM products",
        Expected::Unsupported("INTERSECT")
    );
    push!(
        "uua_oos_agg",
        "union-to-union-all",
        PRODUCTS2,
        "SELECT id, COUNT(*) FROM products GROUP BY id UNION SELECT id FROM products",
        "SELECT id FROM products",
        Expected::Unsupported("GROUP BY")
    );

    // ── in-to-join ───────────────────────────────────────────────────────
    push!("inj_pos_basic", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Proven);
    push!("inj_neg_star_shape", "in-to-join", ORDERS_USERS,
        "SELECT * FROM orders WHERE user_id IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::NoProofStrategy("unexpected shapes"));
    push!("inj_oos_subquery_where", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users WHERE name = 'x')",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("WHERE inside IN subquery"));
    push!("inj_pos_big_keys", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE id IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.id",
        Expected::Proven);
    push!("inj_oos_and_where", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) AND id = 1",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id WHERE id = 1",
        Expected::Unsupported("subqueries / LIKE / IN-list out of slice"));
    push!("inj_neg_agg_subq", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT COUNT(*) FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("function 'count' not in the expression whitelist"));
    push!("inj_neg_key_diff", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.name = orders.user_id",
        Expected::NoProofStrategy("IN key and join key differ"));
    push!("inj_oos_join_subq", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users, products)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("IN subquery over multiple/joined FROM tables"));
    push!(
        "inj_oos_inlist",
        "in-to-join",
        ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (1, 2, 3)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders",
        Expected::Unsupported("out of slice")
    );
    // B1 regression (third review): clauses INSIDE the IN subquery used to be
    // silently dropped while the kernel certified `Equivalent`. Each of these
    // must be refused with a named reason.
    push!("inj_oos_subquery_orderby_limit", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users ORDER BY id LIMIT 1)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("ORDER BY"));
    push!("inj_oos_subquery_limit", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users LIMIT 1)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("LIMIT / OFFSET / FETCH"));
    push!("inj_oos_subquery_for_update", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users FOR UPDATE)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("FOR UPDATE / FOR SHARE"));
    push!("inj_oos_subquery_distinct_on", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT DISTINCT ON (id) id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("DISTINCT ON"));
    push!("inj_oos_subquery_into", "in-to-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id INTO tmp FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.user_id",
        Expected::Unsupported("SELECT INTO / BULK COLLECT"));

    // ── not-in-to-anti-join (NOT NULL premises explicit) ─────────────────
    push!("nja_pos_basic", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.id IS NULL",
        Expected::Proven);
    push!("nja_pos_big", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.amount WHERE users.id IS NULL",
        Expected::Proven);
    // Join condition written outer-key-first (`orders.amount = users.id`) —
    // exercises the unswapped path of the lemma instantiation.
    push!("nja_pos_outer_key_first", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON orders.amount = users.id WHERE users.id IS NULL",
        Expected::Proven);
    push!("nja_oos_and_where", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT amount FROM users) AND id = 1",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.amount = orders.amount WHERE users.amount IS NULL",
        Expected::Unsupported("subqueries / LIKE / IN-list out of slice"));
    push!("nja_neg_inner_join_form", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders INNER JOIN users ON users.id = orders.amount",
        Expected::NoProofStrategy("rewritten base must be a LEFT JOIN"));
    push!("nja_neg_nullable_inner", "not-in-to-anti-join", ORDERS_USERS_NULLABLE,
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.id IS NULL",
        Expected::NoProofStrategy("NOT NULL premise missing: the inner key column is nullable"));
    push!("nja_neg_isnull_col_mismatch", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.name IS NULL",
        Expected::NoProofStrategy("IS NULL column does not match the inner (right) table's key"));
    // Isolated outer-null refusal: inner key is NOT NULL (so the inner check
    // passes) and only the outer key is nullable — LEFT JOIN+IS NULL keeps
    // NULL-key rows while NOT IN drops them.
    push!("nja_neg_nullable_outer_only", "not-in-to-anti-join", ORDERS_NULLABLE_USERS_STRICT,
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.id IS NULL",
        Expected::NoProofStrategy("NOT NULL premise missing: the outer key column is nullable"));
    push!("nja_oos_agg", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT amount FROM users GROUP BY amount)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.amount = orders.amount WHERE users.amount IS NULL",
        Expected::Unsupported("aggregation inside IN subquery"));
    push!("nja_oos_subquery", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users WHERE EXISTS (SELECT 1 FROM products))",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.id IS NULL",
        Expected::Unsupported("WHERE inside IN subquery"));
    push!("nja_oos_subquery_limit", "not-in-to-anti-join", ORDERS_USERS,
        "SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users LIMIT 1)",
        "SELECT orders.id, orders.user_id, orders.amount FROM orders LEFT JOIN users ON users.id = orders.user_id WHERE users.id IS NULL",
        Expected::Unsupported("LIMIT / OFFSET / FETCH"));

    // ── concat-align ─────────────────────────────────────────────────────
    push!(
        "cat_pos_basic",
        "concat-align",
        USERS3,
        "SELECT name || email FROM users",
        "SELECT concat(name, email) FROM users",
        Expected::Proven
    );
    push!(
        "cat_pos_mixed",
        "concat-align",
        USERS3,
        "SELECT name || 'x' FROM users",
        "SELECT concat(name, 'x') FROM users",
        Expected::Proven
    );
    push!(
        "cat_pos_3col",
        "concat-align",
        USERS3,
        "SELECT id, name || email FROM users",
        "SELECT id, concat(name, email) FROM users",
        Expected::Proven
    );
    push!(
        "cat_pos_multi",
        "concat-align",
        USERS3,
        "SELECT name || 'a', email || 'b' FROM users",
        "SELECT concat(name, 'a'), concat(email, 'b') FROM users",
        Expected::Proven
    );
    push!(
        "cat_pos_swap_operands",
        "concat-align",
        USERS3,
        "SELECT email || name FROM users",
        "SELECT concat(email, name) FROM users",
        Expected::Proven
    );
    push!(
        "cat_neg_operand_diff",
        "concat-align",
        USERS3,
        "SELECT name || email FROM users",
        "SELECT concat(email, name) FROM users",
        Expected::NoProofStrategy("target pair is not an A-mode ‖ → concat rewrite")
    );
    push!(
        "cat_neg_still_concat",
        "concat-align",
        USERS3,
        "SELECT name || email FROM users",
        "SELECT name || email FROM users",
        Expected::NoProofStrategy("no ‖ → concat rewrite found")
    );
    push!(
        "cat_neg_where",
        "concat-align",
        USERS3,
        "SELECT name || email FROM users WHERE id = 1",
        "SELECT concat(name, email) FROM users WHERE id = 1",
        Expected::NoProofStrategy("sides must be plain projections")
    );
    push!(
        "cat_oos_substr",
        "concat-align",
        USERS3,
        "SELECT substr(name, 1, 2) FROM users",
        "SELECT substr(name, 1, 2) FROM users",
        Expected::Unsupported("outside the modeled slice")
    );
    push!(
        "cat_oos_order",
        "concat-align",
        USERS3,
        "SELECT name || email FROM users ORDER BY name",
        "SELECT concat(name, email) FROM users ORDER BY name",
        Expected::Unsupported("ORDER BY")
    );

    // ── mod-zero-guard ───────────────────────────────────────────────────
    push!(
        "mod_pos_basic",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price, 0) FROM products",
        "SELECT price FROM products",
        Expected::Proven
    );
    push!(
        "mod_pos_col",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(id, 0) FROM products",
        "SELECT id FROM products",
        Expected::Proven
    );
    push!(
        "mod_pos_expr",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price + 1, 0) FROM products",
        "SELECT price + 1 FROM products",
        Expected::Proven
    );
    push!(
        "mod_pos_where",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT id, MOD(price, 0) FROM products",
        "SELECT id, price FROM products",
        Expected::Proven
    );
    push!(
        "mod_pos_two",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price, 0), MOD(id, 0) FROM products",
        "SELECT price, id FROM products",
        Expected::Proven
    );
    push!(
        "mod_neg_nonzero",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price, 2) FROM products",
        "SELECT price FROM products",
        Expected::Unsupported("MOD guard theorem covers only the zero divisor")
    );
    push!(
        "mod_neg_wrong_target",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price, 0) FROM products",
        "SELECT id FROM products",
        Expected::NoProofStrategy("target pair is not a MOD(n, 0) → n rewrite")
    );
    push!(
        "mod_oos_agg",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price, 0) FROM products GROUP BY price",
        "SELECT price FROM products GROUP BY price",
        Expected::Unsupported("GROUP BY")
    );
    push!(
        "mod_oos_like",
        "mod-zero-guard",
        PRODUCTS2,
        "SELECT MOD(price, 0) FROM products WHERE name LIKE 'a%'",
        "SELECT price FROM products WHERE name LIKE 'a%'",
        Expected::Unsupported("out of slice")
    );

    // ── nvl-to-coalesce ──────────────────────────────────────────────────
    push!(
        "nvc_pos_basic",
        "nvl-to-coalesce",
        USERS3,
        "SELECT id, NVL(name, 'x') FROM users",
        "SELECT id, COALESCE(name, 'x') FROM users",
        Expected::Proven
    );
    push!(
        "nvc_pos_num",
        "nvl-to-coalesce",
        PRODUCTS2,
        "SELECT NVL(price, 0) FROM products",
        "SELECT COALESCE(price, 0) FROM products",
        Expected::Proven
    );
    push!(
        "nvc_pos_where",
        "nvl-to-coalesce",
        USERS3,
        "SELECT id, NVL(name, 'x') FROM users WHERE id = 1",
        "SELECT id, COALESCE(name, 'x') FROM users WHERE id = 1",
        Expected::Proven
    );
    push!(
        "nvc_pos_multi",
        "nvl-to-coalesce",
        USERS3,
        "SELECT NVL(name, 'a'), NVL(email, 'b') FROM users",
        "SELECT COALESCE(name, 'a'), COALESCE(email, 'b') FROM users",
        Expected::Proven
    );
    push!(
        "nvc_neg_star_base",
        "nvl-to-coalesce",
        PRODUCTS2,
        "SELECT * FROM products",
        "SELECT * FROM products",
        Expected::NoProofStrategy("unexpected shapes")
    );
    push!(
        "nvc_neg_3arg",
        "nvl-to-coalesce",
        USERS3,
        "SELECT COALESCE(name, email, 'x') FROM users",
        "SELECT COALESCE(name, email, 'x') FROM users",
        Expected::Unsupported("function 'coalesce' not in the expression whitelist")
    );
    push!(
        "nvc_neg_args_diff",
        "nvl-to-coalesce",
        USERS3,
        "SELECT NVL(name, 'x') FROM users",
        "SELECT COALESCE(name, 'y') FROM users",
        Expected::NoProofStrategy("target lists differ")
    );
    push!(
        "nvc_neg_bases_diff",
        "nvl-to-coalesce",
        USERS3,
        "SELECT id, NVL(name, 'x') FROM users WHERE id IN (SELECT id FROM users)",
        "SELECT id, COALESCE(name, 'x') FROM users",
        Expected::NoProofStrategy("filters or bases differ")
    );
    push!(
        "nvc_oos_limit",
        "nvl-to-coalesce",
        PRODUCTS2,
        "SELECT NVL(price, 0) FROM products LIMIT 1",
        "SELECT COALESCE(price, 0) FROM products LIMIT 1",
        Expected::Unsupported("LIMIT")
    );

    // ── decode-to-case ───────────────────────────────────────────────────
    push!(
        "dec_pos_basic",
        "decode-to-case",
        USERS3,
        "SELECT DECODE(name, 'a', 1, 0) FROM users",
        "SELECT CASE name WHEN 'a' THEN 1 ELSE 0 END FROM users",
        Expected::Proven
    );
    push!(
        "dec_pos_twopair",
        "decode-to-case",
        USERS3,
        "SELECT DECODE(name, 'a', 1, 'b', 2, 0) FROM users",
        "SELECT CASE name WHEN 'a' THEN 1 WHEN 'b' THEN 2 ELSE 0 END FROM users",
        Expected::Proven
    );
    push!(
        "dec_pos_noelse",
        "decode-to-case",
        PRODUCTS2,
        "SELECT DECODE(price, 1, 'one', NULL) FROM products",
        "SELECT CASE price WHEN 1 THEN 'one' END FROM products",
        Expected::Proven
    );
    push!(
        "dec_pos_where",
        "decode-to-case",
        USERS3,
        "SELECT id, DECODE(name, 'a', 1, 0) FROM users WHERE id = 1",
        "SELECT id, CASE name WHEN 'a' THEN 1 ELSE 0 END FROM users WHERE id = 1",
        Expected::Proven
    );
    push!(
        "dec_pos_num",
        "decode-to-case",
        PRODUCTS2,
        "SELECT DECODE(price, 1, 'x', 'y') FROM products",
        "SELECT CASE price WHEN 1 THEN 'x' ELSE 'y' END FROM products",
        Expected::Proven
    );
    push!(
        "dec_neg_pairs_diff",
        "decode-to-case",
        USERS3,
        "SELECT DECODE(name, 'a', 1, 0) FROM users",
        "SELECT CASE name WHEN 'b' THEN 1 ELSE 0 END FROM users",
        Expected::NoProofStrategy("target lists differ")
    );
    push!(
        "dec_neg_default_diff",
        "decode-to-case",
        USERS3,
        "SELECT DECODE(name, 'a', 1, 0) FROM users",
        "SELECT CASE name WHEN 'a' THEN 1 ELSE 9 END FROM users",
        Expected::NoProofStrategy("target lists differ")
    );
    push!(
        "dec_neg_where_diff",
        "decode-to-case",
        USERS3,
        "SELECT DECODE(name, 'a', 1, 0) FROM users WHERE id IN (SELECT id FROM users)",
        "SELECT CASE name WHEN 'a' THEN 1 ELSE 0 END FROM users",
        Expected::NoProofStrategy("filters or bases differ")
    );
    push!(
        "dec_oos_join",
        "decode-to-case",
        PRODUCTS2,
        "SELECT DECODE(price, 1, 'x', 'y') FROM products, users",
        "SELECT CASE price WHEN 1 THEN 'x' ELSE 'y' END FROM products",
        Expected::Unsupported("comma-separated FROM")
    );

    v
}

pub const REGRESS_CASES: &[(&str, &str)] = &[
    ("001_select_star_basic", "eliminate-select-star"),
    ("002_select_star_missing_column", "eliminate-select-star"),
    ("003_select_star_wrong_predicate", "eliminate-select-star"),
    ("010_subquery_to_join_exists", "subquery-to-join"),
    ("011_subquery_to_join_lost_condition", "subquery-to-join"),
    ("012_subquery_to_join_in_pk", "subquery-to-join"),
    ("013_subquery_to_join_in_no_pk", "subquery-to-join"),
    ("020_union_to_union_all_disjoint_pk", "union-to-union-all"),
    ("021_union_to_union_all_overlap", "union-to-union-all"),
    ("030_between_to_eq_single_bound", "between-to-eq"),
    ("031_between_to_eq_different_bounds", "between-to-eq"),
    ("040_nvl_to_case_basic", "nvl-to-case"),
    ("041_nvl_to_case_flipped", "nvl-to-case"),
    ("050_or_to_union_all_disjoint_pk", "or-to-union-all"),
    ("051_or_to_union_all_overlap", "or-to-union-all"),
];
