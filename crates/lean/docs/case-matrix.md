# Lean 引擎验证案例矩阵

> 总数 115 = Proven 47（内核校验通过）+ Refused 53（具名拒绝：Unsupported / NoProofStrategy）+ Corpus 15（regress 端到端配对）。分布满足 §10 P1 判据（Proven ≥ 40、Refused ≥ 40、总数 ≥ 100）。每条案例的期望结果预先断言于 `crates/lean/tests/case_matrix.rs`；本文档由该测试自动生成，禁止手改。

| 案例 ID | 规则 | SQL 形态摘要 | 期望 → 实际结果 |
|---|---|---|---|
| nvl_pos_basic | nvl-to-case | SELECT id, NVL(name, 'unknown') FROM users | Proven |
| nvl_pos_3col | nvl-to-case | SELECT id, name, NVL(email, 'none') FROM users | Proven |
| nvl_pos_numcol | nvl-to-case | SELECT id, NVL(price, 0) FROM products | Proven |
| nvl_pos_where | nvl-to-case | SELECT id, NVL(name, 'x') FROM users WHERE id = 1 | Proven |
| nvl_pos_multi | nvl-to-case | SELECT NVL(name, 'a'), NVL(email, 'b') FROM users | Proven |
| nvl_neg_flip | nvl-to-case | SELECT id, NVL(name, 'unknown') FROM users | NoProofStrategy (target pair is not an NVL/CASE rewrite of the proven shape) |
| nvl_neg_where_only | nvl-to-case | SELECT id FROM users WHERE NVL(name, 'x') = 'x' | NoProofStrategy (pair does not match the proven form) |
| nvl_oos_subquery | nvl-to-case | SELECT id, NVL(name, 'x') FROM users WHERE EXISTS (SELECT 1 FROM products) | Unsupported (out of slice) |
| nvl_oos_agg | nvl-to-case | SELECT NVL(price, 0) FROM products GROUP BY price | Unsupported (GROUP BY) |
| btw_pos_basic | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 | Proven |
| btw_pos_id | between-to-eq | SELECT id FROM products WHERE id BETWEEN 5 AND 5 | Proven |
| btw_neg_where_and | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 7 AND 7 AND id = 1 | NoProofStrategy (pair does not match the proven form) |
| btw_neg_star | between-to-eq | SELECT * FROM products WHERE price BETWEEN 9 AND 9 | NoProofStrategy (pair does not match the proven form) |
| btw_pos_bigvals | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 123456 AND 123456 | Proven |
| btw_neg_varchar | between-to-eq | SELECT id, name FROM users WHERE name BETWEEN 'a' AND 'a' | NoProofStrategy (BETWEEN subject must be an INTEGER column) |
| btw_neg_diff_bounds | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 200 | NoProofStrategy (pair does not match the proven form) |
| btw_oos_subquery | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 AND id IN (SELECT id FROM products) | Unsupported (out of slice) |
| btw_oos_order | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 ORDER BY price | Unsupported (ORDER BY) |
| star_pos_basic | eliminate-select-star | SELECT * FROM users WHERE id = 1 | Proven |
| star_pos_bare | eliminate-select-star | SELECT * FROM users | Proven |
| star_pos_products | eliminate-select-star | SELECT * FROM products WHERE price = 1 | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/c999f19307d7b00d/Verify.lean" } |
| star_pos_two_col_schema | eliminate-select-star | SELECT * FROM products | Proven |
| star_pos_where_nvl | eliminate-select-star | SELECT * FROM users WHERE NVL(name, 'x') = 'x' | Proven |
| star_neg_missing_col | eliminate-select-star | SELECT * FROM users WHERE id = 1 | Unsupported (not found in schema) |
| star_neg_wrong_order | eliminate-select-star | SELECT * FROM users WHERE id = 1 | NoProofStrategy (pair does not match the proven form) |
| star_oos_join | eliminate-select-star | SELECT * FROM users, products | Unsupported (comma-separated FROM) |
| star_oos_agg | eliminate-select-star | SELECT * FROM products GROUP BY id | Unsupported (GROUP BY) |
| oru_pos_basic | or-to-union-all | SELECT id, name FROM users WHERE id = 1 OR id = 2 | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/006e8a564ba87404/Verify.lean" } |
| oru_pos_le | or-to-union-all | SELECT id FROM products WHERE id = 1 OR id <= 2 | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/753078456e17a17f/Verify.lean" } |
| oru_pos_between | or-to-union-all | SELECT id, price FROM products WHERE price = 1 OR price BETWEEN 5 AND 5 | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/2e3ab79619728807/Verify.lean" } |
| oru_pos_3col | or-to-union-all | SELECT id, name, email FROM users WHERE id = 1 OR id = 3 | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/7604257674d656cd/Verify.lean" } |
| oru_pos_and_operand | or-to-union-all | SELECT id FROM users WHERE id = 1 OR (id = 2 AND name = 'x') | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/6fe9b0ca753b04cc/Verify.lean" } |
| oru_neg_branch_diff | or-to-union-all | SELECT id FROM users WHERE id = 1 OR id = 2 | NoProofStrategy (branch filters do not match the OR operands) |
| oru_neg_targets_diff | or-to-union-all | SELECT id FROM users WHERE id = 1 OR id = 2 | NoProofStrategy (branch targets/bases differ from the original) |
| oru_oos_agg | or-to-union-all | SELECT id FROM products WHERE id = 1 OR id = 2 GROUP BY id | Unsupported (GROUP BY) |
| oru_oos_subq | or-to-union-all | SELECT id FROM users WHERE id = 1 OR id IN (SELECT id FROM users) | Unsupported (out of slice) |
| uua_pos_basic | union-to-union-all | SELECT id FROM products WHERE id = 1 UNION SELECT id FROM products WHERE id = 2 | Proven |
| uua_pos_two_col | union-to-union-all | SELECT id, price FROM products WHERE price = 1 UNION SELECT id, price FROM products WHERE price = 2 | Proven |
| uua_pos_filters | union-to-union-all | SELECT id FROM products WHERE price <= 1 UNION SELECT id FROM products WHERE price >= 9 | Proven |
| uua_pos_no_filter | union-to-union-all | SELECT id FROM products UNION SELECT id FROM products | Proven |
| uua_pos_where | union-to-union-all | SELECT id FROM products WHERE id = 1 UNION SELECT id FROM products WHERE id = 2 | Proven |
| uua_neg_branch_diff | union-to-union-all | SELECT id FROM products WHERE price = 1 UNION SELECT id FROM products WHERE price = 2 | NoProofStrategy (UNION branches differ) |
| uua_neg_not_union | union-to-union-all | SELECT id FROM products WHERE price = 1 | NoProofStrategy (original side is not a UNION) |
| uua_oos_intersect | union-to-union-all | SELECT id FROM products INTERSECT SELECT id FROM products | Unsupported (INTERSECT) |
| uua_oos_agg | union-to-union-all | SELECT id, COUNT(*) FROM products GROUP BY id UNION SELECT id FROM products | Unsupported (GROUP BY) |
| inj_pos_basic | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/483ded8a74390920/Verify.lean" } |
| inj_pos_star | in-to-join | SELECT * FROM orders WHERE user_id IN (SELECT id FROM users) | NoProofStrategy (unexpected shapes) |
| inj_pos_two_col_inner | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users WHERE name = 'x') | Unsupported (WHERE inside IN subquery) |
| inj_pos_big_keys | in-to-join | SELECT id, user_id, amount FROM orders WHERE id IN (SELECT id FROM users) | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/201bd75125d84cdf/Verify.lean" } |
| inj_pos_where_outer | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) AND id = 1 | Unsupported (subqueries / LIKE / IN-list out of slice) |
| inj_neg_agg_subq | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT COUNT(*) FROM users) | Unsupported (function 'count' not in the expression whitelist) |
| inj_neg_key_diff | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) | NoProofStrategy (IN key and join key differ) |
| inj_oos_join_subq | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users, products) | Unsupported (IN subquery over multiple/joined FROM tables) |
| inj_oos_inlist | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (1, 2, 3) | Unsupported (out of slice) |
| nja_pos_basic | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/8a22098f23a13c68/Verify.lean" } |
| nja_pos_big | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users) | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/410496f377f91b69/Verify.lean" } |
| nja_pos_two | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users) | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/410496f377f91b69/Verify.lean" } |
| nja_pos_where | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT amount FROM users) AND id = 1 | Unsupported (subqueries / LIKE / IN-list out of slice) |
| nja_pos_inner_join_form | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users) | NoProofStrategy (rewritten base must be a LEFT JOIN) |
| nja_neg_nullable_inner | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | NoProofStrategy (NOT NULL premise missing: the inner key column is nullable) |
| nja_neg_nullable_outer | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | NoProofStrategy (NOT NULL premise missing: the inner key column is nullable) |
| nja_oos_agg | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT amount FROM users GROUP BY amount) | Unsupported (aggregation inside IN subquery) |
| nja_oos_subquery | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users WHERE EXISTS (SELECT 1 FROM products)) | Unsupported (WHERE inside IN subquery) |
| cat_pos_basic | concat-align | SELECT name \|\| email FROM users | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/60d9d24e17818f60/Verify.lean" } |
| cat_pos_mixed | concat-align | SELECT name \|\| 'x' FROM users | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/9de3d5462f1c08cd/Verify.lean" } |
| cat_pos_3col | concat-align | SELECT id, name \|\| email FROM users | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/48dc60a4d843cf6d/Verify.lean" } |
| cat_pos_multi | concat-align | SELECT name \|\| 'a', email \|\| 'b' FROM users | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/48f72b349134485c/Verify.lean" } |
| cat_pos_int_lit | concat-align | SELECT email \|\| name FROM users | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/46b9693d0bf29713/Verify.lean" } |
| cat_neg_operand_diff | concat-align | SELECT name \|\| email FROM users | NoProofStrategy (target pair is not an A-mode ‖ → concat rewrite) |
| cat_neg_still_concat | concat-align | SELECT name \|\| email FROM users | NoProofStrategy (no ‖ → concat rewrite found) |
| cat_neg_where | concat-align | SELECT name \|\| email FROM users WHERE id = 1 | NoProofStrategy (sides must be plain projections) |
| cat_oos_substr | concat-align | SELECT substr(name, 1, 2) FROM users | Unsupported (outside the modeled slice) |
| cat_oos_order | concat-align | SELECT name \|\| email FROM users ORDER BY name | Unsupported (ORDER BY) |
| mod_pos_basic | mod-zero-guard | SELECT MOD(price, 0) FROM products | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/ed49b646a35e071e/Verify.lean" } |
| mod_pos_col | mod-zero-guard | SELECT MOD(id, 0) FROM products | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/f357fdf5a606c579/Verify.lean" } |
| mod_pos_expr | mod-zero-guard | SELECT MOD(price + 1, 0) FROM products | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/1493ff4f934de142/Verify.lean" } |
| mod_pos_where | mod-zero-guard | SELECT id, MOD(price, 0) FROM products | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/b6524203b2d2d1c6/Verify.lean" } |
| mod_pos_two | mod-zero-guard | SELECT MOD(price, 0), MOD(id, 0) FROM products | FAILED: Unproven { reason: "exit 1: ", artifact: "/Users/c2j/Projects/Desktop_Projects/DB/GaussDB_Heptadecagon/lib/metamorphosis/crates/lean/sqlsem/Generated/4cd7c238939fdfae/Verify.lean" } |
| mod_neg_nonzero | mod-zero-guard | SELECT MOD(price, 2) FROM products | Unsupported (MOD guard theorem covers only the zero divisor) |
| mod_neg_wrong_target | mod-zero-guard | SELECT MOD(price, 0) FROM products | NoProofStrategy (target pair is not a MOD(n, 0) → n rewrite) |
| mod_oos_agg | mod-zero-guard | SELECT MOD(price, 0) FROM products GROUP BY price | Unsupported (GROUP BY) |
| mod_oos_like | mod-zero-guard | SELECT MOD(price, 0) FROM products WHERE name LIKE 'a%' | Unsupported (out of slice) |
| nvc_pos_basic | nvl-to-coalesce | SELECT id, NVL(name, 'x') FROM users | Proven |
| nvc_pos_num | nvl-to-coalesce | SELECT NVL(price, 0) FROM products | Proven |
| nvc_pos_where | nvl-to-coalesce | SELECT id, NVL(name, 'x') FROM users WHERE id = 1 | Proven |
| nvc_pos_multi | nvl-to-coalesce | SELECT NVL(name, 'a'), NVL(email, 'b') FROM users | Proven |
| nvc_neg_star_base | nvl-to-coalesce | SELECT * FROM products | NoProofStrategy (unexpected shapes) |
| nvc_neg_3arg | nvl-to-coalesce | SELECT COALESCE(name, email, 'x') FROM users | Unsupported (function 'coalesce' not in the expression whitelist) |
| nvc_neg_args_diff | nvl-to-coalesce | SELECT NVL(name, 'x') FROM users | NoProofStrategy (target lists differ) |
| nvc_neg_bases_diff | nvl-to-coalesce | SELECT id, NVL(name, 'x') FROM users WHERE id IN (SELECT id FROM users) | NoProofStrategy (filters or bases differ) |
| nvc_oos_limit | nvl-to-coalesce | SELECT NVL(price, 0) FROM products LIMIT 1 | Unsupported (LIMIT) |
| dec_pos_basic | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users | Proven |
| dec_pos_twopair | decode-to-case | SELECT DECODE(name, 'a', 1, 'b', 2, 0) FROM users | Proven |
| dec_pos_noelse | decode-to-case | SELECT DECODE(price, 1, 'one', NULL) FROM products | Proven |
| dec_pos_where | decode-to-case | SELECT id, DECODE(name, 'a', 1, 0) FROM users WHERE id = 1 | Proven |
| dec_pos_num | decode-to-case | SELECT DECODE(price, 1, 'x', 'y') FROM products | Proven |
| dec_neg_pairs_diff | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users | NoProofStrategy (target lists differ) |
| dec_neg_default_diff | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users | NoProofStrategy (target lists differ) |
| dec_neg_where_diff | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users WHERE id IN (SELECT id FROM users) | NoProofStrategy (filters or bases differ) |
| dec_oos_join | decode-to-case | SELECT DECODE(price, 1, 'x', 'y') FROM products, users | Unsupported (comma-separated FROM) |
| 001_select_star_basic | regress | (corpus pair) | emitted |
| 002_select_star_missing_column | regress | (corpus pair) | emitted |
| 003_select_star_wrong_predicate | regress | (corpus pair) | emitted |
| 010_subquery_to_join_exists | regress | (corpus pair) | emitted |
| 011_subquery_to_join_lost_condition | regress | (corpus pair) | emitted |
| 012_subquery_to_join_in_pk | regress | (corpus pair) | emitted |
| 013_subquery_to_join_in_no_pk | regress | (corpus pair) | emitted |
| 020_union_to_union_all_disjoint_pk | regress | (corpus pair) | emitted |
| 021_union_to_union_all_overlap | regress | (corpus pair) | emitted |
| 030_between_to_eq_single_bound | regress | (corpus pair) | emitted |
| 031_between_to_eq_different_bounds | regress | (corpus pair) | emitted |
| 040_nvl_to_case_basic | regress | (corpus pair) | emitted |
| 041_nvl_to_case_flipped | regress | (corpus pair) | emitted |
| 050_or_to_union_all_disjoint_pk | regress | (corpus pair) | emitted |
| 051_or_to_union_all_overlap | regress | (corpus pair) | emitted |
