# Lean 引擎验证案例矩阵

> 总数 123 = Proven 47（内核校验通过，实际内核结果计数）+ Refused 61（具名拒绝：Unsupported / NoProofStrategy）+ Corpus 15（regress 端到端配对，记录发射判定）。分布满足 §10 P1 判据（Proven ≥ 40、Refused ≥ 40、总数 ≥ 100）。每条案例的期望结果预先断言于 `crates/lean/tests/case_matrix.rs`，任何一条内核失败都会使测试变红；本文档由该测试自动生成，禁止手改。

> **证明深度标注**：`Proven`（实质语义定理，6 条规则）= 两侧为不同的 IR 项、定理携带真实的集合语义 / 3VL 内容；`Proven (definitional lemma)`（定义展开引理，2 条规则：concat-align / mod-zero-guard）= 由仅展开表达式求值器的引理闭合；`Proven (definitional rfl)`（定义性 rfl，3 条规则：union-to-union-all / nvl-to-coalesce / decode-to-case）= 两侧降译为同一 IR 项、证明为 `rfl`，等价性由降译规则本身编码，对「openGauss 语义是否等价」这一问题的证明力为零。三条 rfl 规则在模型片段内**无法**做成实质定理：DECODE 与 CASE 实际 diverge 的特征（NULL=NULL 匹配、隐式类型转换）与 UNION/UNION ALL 实际 diverge 的特征（bag 多重性）都恰好在本片段之外（见 engine-comparison.md §3.2）。

| 案例 ID | 规则 | SQL 形态摘要 | 期望 → 实际结果 |
|---|---|---|---|
| nvl_pos_basic | nvl-to-case | SELECT id, NVL(name, 'unknown') FROM users | Proven → Proven |
| nvl_pos_3col | nvl-to-case | SELECT id, name, NVL(email, 'none') FROM users | Proven → Proven |
| nvl_pos_numcol | nvl-to-case | SELECT id, NVL(price, 0) FROM products | Proven → Proven |
| nvl_pos_where | nvl-to-case | SELECT id, NVL(name, 'x') FROM users WHERE id = 1 | Proven → Proven |
| nvl_pos_multi | nvl-to-case | SELECT NVL(name, 'a'), NVL(email, 'b') FROM users | Proven → Proven |
| nvl_neg_flip | nvl-to-case | SELECT id, NVL(name, 'unknown') FROM users | NoProofStrategy → NoProofStrategy (target pair is not an NVL/CASE rewrite of the proven shape) |
| nvl_neg_where_only | nvl-to-case | SELECT id FROM users WHERE NVL(name, 'x') = 'x' | NoProofStrategy → NoProofStrategy (pair does not match the proven form) |
| nvl_oos_subquery | nvl-to-case | SELECT id, NVL(name, 'x') FROM users WHERE EXISTS (SELECT 1 FROM products) | Unsupported → Unsupported (out of slice) |
| nvl_oos_agg | nvl-to-case | SELECT NVL(price, 0) FROM products GROUP BY price | Unsupported → Unsupported (GROUP BY) |
| btw_pos_basic | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 | Proven → Proven |
| btw_pos_id | between-to-eq | SELECT id FROM products WHERE id BETWEEN 5 AND 5 | Proven → Proven |
| btw_neg_where_and | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 7 AND 7 AND id = 1 | NoProofStrategy → NoProofStrategy (pair does not match the proven form) |
| btw_neg_star | between-to-eq | SELECT * FROM products WHERE price BETWEEN 9 AND 9 | NoProofStrategy → NoProofStrategy (pair does not match the proven form) |
| btw_pos_bigvals | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 123456 AND 123456 | Proven → Proven |
| btw_neg_varchar | between-to-eq | SELECT id, name FROM users WHERE name BETWEEN 'a' AND 'a' | NoProofStrategy → NoProofStrategy (BETWEEN subject must be an INTEGER column) |
| btw_neg_diff_bounds | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 200 | NoProofStrategy → NoProofStrategy (pair does not match the proven form) |
| btw_oos_subquery | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 AND id IN (SELECT id FROM products) | Unsupported → Unsupported (out of slice) |
| btw_oos_order | between-to-eq | SELECT id, price FROM products WHERE price BETWEEN 100 AND 100 ORDER BY price | Unsupported → Unsupported (ORDER BY) |
| star_pos_basic | eliminate-select-star | SELECT * FROM users WHERE id = 1 | Proven → Proven |
| star_pos_bare | eliminate-select-star | SELECT * FROM users | Proven → Proven |
| star_pos_products | eliminate-select-star | SELECT * FROM products WHERE price = 1 | Proven → Proven |
| star_pos_two_col_schema | eliminate-select-star | SELECT * FROM products | Proven → Proven |
| star_pos_where_nvl | eliminate-select-star | SELECT * FROM users WHERE NVL(name, 'x') = 'x' | Proven → Proven |
| star_neg_missing_col | eliminate-select-star | SELECT * FROM users WHERE id = 1 | Unsupported → Unsupported (not found in schema) |
| star_neg_wrong_order | eliminate-select-star | SELECT * FROM users WHERE id = 1 | NoProofStrategy → NoProofStrategy (pair does not match the proven form) |
| star_oos_join | eliminate-select-star | SELECT * FROM users, products | Unsupported → Unsupported (comma-separated FROM) |
| star_oos_agg | eliminate-select-star | SELECT * FROM products GROUP BY id | Unsupported → Unsupported (GROUP BY) |
| oru_pos_basic | or-to-union-all | SELECT id, name FROM users WHERE id = 1 OR id = 2 | Proven → Proven |
| oru_pos_le | or-to-union-all | SELECT id FROM products WHERE id = 1 OR id <= 2 | Proven → Proven |
| oru_pos_between | or-to-union-all | SELECT id, price FROM products WHERE price = 1 OR price BETWEEN 5 AND 5 | Proven → Proven |
| oru_pos_3col | or-to-union-all | SELECT id, name, email FROM users WHERE id = 1 OR id = 3 | Proven → Proven |
| oru_pos_and_operand | or-to-union-all | SELECT id FROM users WHERE id = 1 OR (id = 2 AND name = 'x') | Proven → Proven |
| oru_neg_branch_diff | or-to-union-all | SELECT id FROM users WHERE id = 1 OR id = 2 | NoProofStrategy → NoProofStrategy (branch filters do not match the OR operands) |
| oru_neg_targets_diff | or-to-union-all | SELECT id FROM users WHERE id = 1 OR id = 2 | NoProofStrategy → NoProofStrategy (branch targets/bases differ from the original) |
| oru_oos_agg | or-to-union-all | SELECT id FROM products WHERE id = 1 OR id = 2 GROUP BY id | Unsupported → Unsupported (GROUP BY) |
| oru_oos_subq | or-to-union-all | SELECT id FROM users WHERE id = 1 OR id IN (SELECT id FROM users) | Unsupported → Unsupported (out of slice) |
| uua_pos_basic | union-to-union-all | SELECT id FROM products WHERE id = 1 UNION SELECT id FROM products WHERE id = 2 | Proven → Proven (definitional rfl) |
| uua_pos_two_col | union-to-union-all | SELECT id, price FROM products WHERE price = 1 UNION SELECT id, price FROM products WHERE price = 2 | Proven → Proven (definitional rfl) |
| uua_pos_filters | union-to-union-all | SELECT id FROM products WHERE price <= 1 UNION SELECT id FROM products WHERE price >= 9 | Proven → Proven (definitional rfl) |
| uua_pos_no_filter | union-to-union-all | SELECT id FROM products UNION SELECT id FROM products | Proven → Proven (definitional rfl) |
| uua_pos_and_filters | union-to-union-all | SELECT id FROM products WHERE price = 1 AND id = 1 UNION SELECT id FROM products WHERE price = 2 AND id = 2 | Proven → Proven (definitional rfl) |
| uua_oos_width_mismatch | union-to-union-all | SELECT id FROM products WHERE price = 1 UNION SELECT id, price FROM products WHERE price = 2 | Unsupported → Unsupported (UNION branch width mismatch) |
| uua_neg_branch_diff | union-to-union-all | SELECT id FROM products WHERE price = 1 UNION SELECT id FROM products WHERE price = 2 | NoProofStrategy → NoProofStrategy (UNION branches differ) |
| uua_neg_not_union | union-to-union-all | SELECT id FROM products WHERE price = 1 | NoProofStrategy → NoProofStrategy (original side is not a UNION) |
| uua_oos_intersect | union-to-union-all | SELECT id FROM products INTERSECT SELECT id FROM products | Unsupported → Unsupported (INTERSECT) |
| uua_oos_agg | union-to-union-all | SELECT id, COUNT(*) FROM products GROUP BY id UNION SELECT id FROM products | Unsupported → Unsupported (GROUP BY) |
| inj_pos_basic | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) | Proven → Proven |
| inj_neg_star_shape | in-to-join | SELECT * FROM orders WHERE user_id IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (unexpected shapes) |
| inj_oos_subquery_where | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users WHERE name = 'x') | Unsupported → Unsupported (WHERE inside IN subquery) |
| inj_pos_big_keys | in-to-join | SELECT id, user_id, amount FROM orders WHERE id IN (SELECT id FROM users) | Proven → Proven |
| inj_oos_and_where | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) AND id = 1 | Unsupported → Unsupported (subqueries / LIKE / IN-list out of slice) |
| inj_neg_agg_subq | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT COUNT(*) FROM users) | Unsupported → Unsupported (function 'count' not in the expression whitelist) |
| inj_neg_key_diff | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (IN key and join key differ) |
| inj_oos_join_subq | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users, products) | Unsupported → Unsupported (IN subquery over multiple/joined FROM tables) |
| inj_oos_inlist | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (1, 2, 3) | Unsupported → Unsupported (out of slice) |
| inj_oos_subquery_orderby_limit | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users ORDER BY id LIMIT 1) | Unsupported → Unsupported (ORDER BY) |
| inj_oos_subquery_limit | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users LIMIT 1) | Unsupported → Unsupported (LIMIT / OFFSET / FETCH) |
| inj_oos_subquery_for_update | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id FROM users FOR UPDATE) | Unsupported → Unsupported (FOR UPDATE / FOR SHARE) |
| inj_oos_subquery_distinct_on | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT DISTINCT ON (id) id FROM users) | Unsupported → Unsupported (DISTINCT ON) |
| inj_oos_subquery_into | in-to-join | SELECT id, user_id, amount FROM orders WHERE user_id IN (SELECT id INTO tmp FROM users) | Unsupported → Unsupported (SELECT INTO / BULK COLLECT) |
| nja_pos_basic | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | Proven → Proven |
| nja_pos_big | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users) | Proven → Proven |
| nja_pos_outer_key_first | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users) | Proven → Proven |
| nja_oos_and_where | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT amount FROM users) AND id = 1 | Unsupported → Unsupported (subqueries / LIKE / IN-list out of slice) |
| nja_neg_inner_join_form | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (rewritten base must be a LEFT JOIN) |
| nja_neg_nullable_inner | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (NOT NULL premise missing: the inner key column is nullable) |
| nja_neg_isnull_col_mismatch | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (IS NULL column does not match the inner (right) table's key) |
| nja_neg_nullable_outer_only | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (NOT NULL premise missing: the outer key column is nullable) |
| nja_oos_agg | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE amount NOT IN (SELECT amount FROM users GROUP BY amount) | Unsupported → Unsupported (aggregation inside IN subquery) |
| nja_oos_subquery | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users WHERE EXISTS (SELECT 1 FROM products)) | Unsupported → Unsupported (WHERE inside IN subquery) |
| nja_oos_subquery_limit | not-in-to-anti-join | SELECT id, user_id, amount FROM orders WHERE user_id NOT IN (SELECT id FROM users LIMIT 1) | Unsupported → Unsupported (LIMIT / OFFSET / FETCH) |
| cat_pos_basic | concat-align | SELECT name \|\| email FROM users | Proven → Proven (definitional lemma) |
| cat_pos_mixed | concat-align | SELECT name \|\| 'x' FROM users | Proven → Proven (definitional lemma) |
| cat_pos_3col | concat-align | SELECT id, name \|\| email FROM users | Proven → Proven (definitional lemma) |
| cat_pos_multi | concat-align | SELECT name \|\| 'a', email \|\| 'b' FROM users | Proven → Proven (definitional lemma) |
| cat_pos_swap_operands | concat-align | SELECT email \|\| name FROM users | Proven → Proven (definitional lemma) |
| cat_neg_operand_diff | concat-align | SELECT name \|\| email FROM users | NoProofStrategy → NoProofStrategy (target pair is not an A-mode ‖ → concat rewrite) |
| cat_neg_still_concat | concat-align | SELECT name \|\| email FROM users | NoProofStrategy → NoProofStrategy (no ‖ → concat rewrite found) |
| cat_neg_where | concat-align | SELECT name \|\| email FROM users WHERE id = 1 | NoProofStrategy → NoProofStrategy (sides must be plain projections) |
| cat_oos_substr | concat-align | SELECT substr(name, 1, 2) FROM users | Unsupported → Unsupported (outside the modeled slice) |
| cat_oos_order | concat-align | SELECT name \|\| email FROM users ORDER BY name | Unsupported → Unsupported (ORDER BY) |
| mod_pos_basic | mod-zero-guard | SELECT MOD(price, 0) FROM products | Proven → Proven (definitional lemma) |
| mod_pos_col | mod-zero-guard | SELECT MOD(id, 0) FROM products | Proven → Proven (definitional lemma) |
| mod_pos_expr | mod-zero-guard | SELECT MOD(price + 1, 0) FROM products | Proven → Proven (definitional lemma) |
| mod_pos_where | mod-zero-guard | SELECT id, MOD(price, 0) FROM products | Proven → Proven (definitional lemma) |
| mod_pos_two | mod-zero-guard | SELECT MOD(price, 0), MOD(id, 0) FROM products | Proven → Proven (definitional lemma) |
| mod_neg_nonzero | mod-zero-guard | SELECT MOD(price, 2) FROM products | Unsupported → Unsupported (MOD guard theorem covers only the zero divisor) |
| mod_neg_wrong_target | mod-zero-guard | SELECT MOD(price, 0) FROM products | NoProofStrategy → NoProofStrategy (target pair is not a MOD(n, 0) → n rewrite) |
| mod_oos_agg | mod-zero-guard | SELECT MOD(price, 0) FROM products GROUP BY price | Unsupported → Unsupported (GROUP BY) |
| mod_oos_like | mod-zero-guard | SELECT MOD(price, 0) FROM products WHERE name LIKE 'a%' | Unsupported → Unsupported (out of slice) |
| nvc_pos_basic | nvl-to-coalesce | SELECT id, NVL(name, 'x') FROM users | Proven → Proven (definitional rfl) |
| nvc_pos_num | nvl-to-coalesce | SELECT NVL(price, 0) FROM products | Proven → Proven (definitional rfl) |
| nvc_pos_where | nvl-to-coalesce | SELECT id, NVL(name, 'x') FROM users WHERE id = 1 | Proven → Proven (definitional rfl) |
| nvc_pos_multi | nvl-to-coalesce | SELECT NVL(name, 'a'), NVL(email, 'b') FROM users | Proven → Proven (definitional rfl) |
| nvc_neg_star_base | nvl-to-coalesce | SELECT * FROM products | NoProofStrategy → NoProofStrategy (unexpected shapes) |
| nvc_neg_3arg | nvl-to-coalesce | SELECT COALESCE(name, email, 'x') FROM users | Unsupported → Unsupported (function 'coalesce' not in the expression whitelist) |
| nvc_neg_args_diff | nvl-to-coalesce | SELECT NVL(name, 'x') FROM users | NoProofStrategy → NoProofStrategy (target lists differ) |
| nvc_neg_bases_diff | nvl-to-coalesce | SELECT id, NVL(name, 'x') FROM users WHERE id IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (filters or bases differ) |
| nvc_oos_limit | nvl-to-coalesce | SELECT NVL(price, 0) FROM products LIMIT 1 | Unsupported → Unsupported (LIMIT) |
| dec_pos_basic | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users | Proven → Proven (definitional rfl) |
| dec_pos_twopair | decode-to-case | SELECT DECODE(name, 'a', 1, 'b', 2, 0) FROM users | Proven → Proven (definitional rfl) |
| dec_pos_noelse | decode-to-case | SELECT DECODE(price, 1, 'one', NULL) FROM products | Proven → Proven (definitional rfl) |
| dec_pos_where | decode-to-case | SELECT id, DECODE(name, 'a', 1, 0) FROM users WHERE id = 1 | Proven → Proven (definitional rfl) |
| dec_pos_num | decode-to-case | SELECT DECODE(price, 1, 'x', 'y') FROM products | Proven → Proven (definitional rfl) |
| dec_neg_pairs_diff | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users | NoProofStrategy → NoProofStrategy (target lists differ) |
| dec_neg_default_diff | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users | NoProofStrategy → NoProofStrategy (target lists differ) |
| dec_neg_where_diff | decode-to-case | SELECT DECODE(name, 'a', 1, 0) FROM users WHERE id IN (SELECT id FROM users) | NoProofStrategy → NoProofStrategy (filters or bases differ) |
| dec_oos_join | decode-to-case | SELECT DECODE(price, 1, 'x', 'y') FROM products, users | Unsupported → Unsupported (comma-separated FROM) |
| 001_select_star_basic | eliminate-select-star | (corpus pair) | corpus → Program (eliminate-select-star) |
| 002_select_star_missing_column | eliminate-select-star | (corpus pair) | corpus → NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) |
| 003_select_star_wrong_predicate | eliminate-select-star | (corpus pair) | corpus → NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) |
| 010_subquery_to_join_exists | subquery-to-join | (corpus pair) | corpus → Unsupported (unsupported feature: predicate form Exists (subqueries / LIKE / IN-list out of slice)) |
| 011_subquery_to_join_lost_condition | subquery-to-join | (corpus pair) | corpus → Unsupported (unsupported feature: predicate form Exists (subqueries / LIKE / IN-list out of slice)) |
| 012_subquery_to_join_in_pk | subquery-to-join | (corpus pair) | corpus → NoProofStrategy (no proof strategy registered for rule 'subquery-to-join') |
| 013_subquery_to_join_in_no_pk | subquery-to-join | (corpus pair) | corpus → NoProofStrategy (no proof strategy registered for rule 'subquery-to-join') |
| 020_union_to_union_all_disjoint_pk | union-to-union-all | (corpus pair) | corpus → Program (union-to-union-all) |
| 021_union_to_union_all_overlap | union-to-union-all | (corpus pair) | corpus → Program (union-to-union-all) |
| 030_between_to_eq_single_bound | between-to-eq | (corpus pair) | corpus → Program (between-to-eq) |
| 031_between_to_eq_different_bounds | between-to-eq | (corpus pair) | corpus → NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) |
| 040_nvl_to_case_basic | nvl-to-case | (corpus pair) | corpus → Program (nvl-to-case) |
| 041_nvl_to_case_flipped | nvl-to-case | (corpus pair) | corpus → NoProofStrategy (nvl-to-case: target pair is not an NVL/CASE rewrite of the proven shape) |
| 050_or_to_union_all_disjoint_pk | or-to-union-all | (corpus pair) | corpus → Program (or-to-union-all) |
| 051_or_to_union_all_overlap | or-to-union-all | (corpus pair) | corpus → Program (or-to-union-all) |
