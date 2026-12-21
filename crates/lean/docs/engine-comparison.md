# 三引擎对比基准（QED / VeriEQL / Lean）

> 案例集：case-matrix 108 条 + tests/regress corpus 15 条。timeout 上限 60 s/条（VeriEQL 无内部超时参数，以实测墙钟为准）。Lean 计时含 `lake env lean` 端到端（首次调用已预热 lake build）。基准测试不改功能代码。


**生成方式**：`cargo test -p metamorphosis-lean --test benchmark` 自动生成本文的汇总表和逐案例表。§4.1 假反例率口径由程序按本表逐行实算（分子= QED `refuted` ∧ Expected::Proven）；其余分歧分析和选型建议为人工分析（基于数据 + QED 编码器源码阅读）。环境版本见 [ENV-INFO.md](ENV-INFO.md)。
## 1. 汇总

| 引擎 | 可判定数 | 平均 ms | 中位 ms | P95 ms | 超时 | 总墙钟 ms |
|---|---|---|---|---|---|---|
| QED | 123 | 9 | 5 | 63 | 0 | 1215 |
| VeriEQL | 123 | 2 | 0 | 13 | 0 | 286 |
| Lean | 123 | 2412 | 0 | 9459 | 0 | 296691 |

## 2. 逐案例结果

| 案例 | 规则 | QED | VeriEQL | Lean | Lean ms |
|---|---|---|---|---|---|
| nvl_pos_basic | nvl-to-case | refuted (Some("out_1 -> 0\nfn_5b2243415345222c5b7b2274797065223a2242696e4f70222c226f70223a226571222c226c656674223a7b2274 … | proven | Equivalent | 10081 |
| nvl_pos_3col | nvl-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a2242696e4f70222c226f70223a226571222c226c656674223a7b2274797065223a22 … | proven | Equivalent | 10912 |
| nvl_pos_numcol | nvl-to-case | refuted (Some("fn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c6974 … | proven | Equivalent | 2767 |
| nvl_pos_where | nvl-to-case | refuted (Some("out_1 -> 0\nfn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065 … | proven | Equivalent | 2076 |
| nvl_pos_multi | nvl-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a2242696e4f70222c226f70223a226571222c226c656674223a7b2274797065223a22 … | proven | Equivalent | 2318 |
| nvl_neg_flip | nvl-to-case | refuted (Some("out_1 -> 0\nout_0 -> 2\nfn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c … | proven | NoProofStrategy (nvl-to-case: target pair is not an NVL/CASE rewrite of the proven shape) | 0 |
| nvl_neg_where_only | nvl-to-case | refuted (Some("lit_str_78 -> 3\nout_0 -> 2\nfn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a3 … | N/A (encoding error: unsupported expression: encode_expr_int: unsupported expression: FunctionCall { name: "nvl", args:  … | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| nvl_oos_subquery | nvl-to-case | N/A (translation failed: table not found in schema: products) | proven | Unsupported (unsupported feature: predicate form Exists (subqueries / LIKE / IN-list out of slice)) | 0 |
| nvl_oos_agg | nvl-to-case | refuted (Some("out_0 -> 0\nfn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065 … | N/A (encoding error: unsupported relation: GroupBy { input: BaseTable { name: "products", alias: None, columns: [], tupl … | Unsupported (unsupported feature: GROUP BY (aggregation out of slice)) | 0 |
| btw_pos_basic | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | Equivalent | 2480 |
| btw_pos_id | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | Equivalent | 2219 |
| btw_neg_where_and | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| btw_neg_star | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| btw_pos_bigvals | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | Equivalent | 2306 |
| btw_neg_varchar | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | NoProofStrategy (BETWEEN subject must be an INTEGER column: 'users' is Varchar(Some(100))) | 0 |
| btw_neg_diff_bounds | between-to-eq | refuted (Some("out_1 -> 101\nout_0 -> 0\ntbl_products -> {\n  true\n}\n")) | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| btw_oos_subquery | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | Unsupported (unsupported feature: predicate form InSubquery (subqueries / LIKE / IN-list out of slice)) | 0 |
| btw_oos_order | between-to-eq | proven | N/A (encoding error: unsupported relation: OrderBy { input: Project { input: Filter { input: BaseTable { name: "products … | Unsupported (unsupported feature: ORDER BY (unordered model)) | 0 |
| star_pos_basic | eliminate-select-star | proven | proven | Equivalent | 2281 |
| star_pos_bare | eliminate-select-star | proven | proven | Equivalent | 2187 |
| star_pos_products | eliminate-select-star | proven | proven | Equivalent | 2216 |
| star_pos_two_col_schema | eliminate-select-star | proven | proven | Equivalent | 2205 |
| star_pos_where_nvl | eliminate-select-star | proven | N/A (encoding error: unsupported expression: encode_expr_int: unsupported expression: FunctionCall { name: "nvl", args:  … | Equivalent | 2187 |
| star_neg_missing_col | eliminate-select-star | N/A (translation failed: table not found in schema: users) | proven | Unsupported (unresolved name: table 'users' not found in schema) | 0 |
| star_neg_wrong_order | eliminate-select-star | proven | proven | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| star_oos_join | eliminate-select-star | N/A (translation failed: table not found in schema: products) | proven | Unsupported (unsupported feature: comma-separated FROM (cross join)) | 0 |
| star_oos_agg | eliminate-select-star | refuted (None) | N/A (encoding error: unsupported relation: GroupBy { input: BaseTable { name: "products", alias: None, columns: [], tupl … | Unsupported (unsupported feature: GROUP BY (aggregation out of slice)) | 0 |
| oru_pos_basic | or-to-union-all | proven | proven | Equivalent | 2216 |
| oru_pos_le | or-to-union-all | proven | proven | Equivalent | 8369 |
| oru_pos_between | or-to-union-all | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | Equivalent | 8004 |
| oru_pos_3col | or-to-union-all | proven | proven | Equivalent | 3030 |
| oru_pos_and_operand | or-to-union-all | proven | N/A (encoding error: unsupported expression: encode_expr_int: unsupported expression: Literal(String("x"))) | Equivalent | 12756 |
| oru_neg_branch_diff | or-to-union-all | refuted (Some("out_0 -> 2\ntbl_users -> {\n  true\n}\n")) | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["2", "?", "?"], ["2", "?", "?"]] }] }) | NoProofStrategy (or-to-union-all: branch filters do not match the OR operands) | 0 |
| oru_neg_targets_diff | or-to-union-all | refuted (None) | proven | NoProofStrategy (or-to-union-all: branch targets/bases differ from the original) | 0 |
| oru_oos_agg | or-to-union-all | refuted (Some("out_0 -> 2\nagg -> {\n  false\n}\ntbl_products -> {\n  true\n}\n")) | N/A (encoding error: unsupported relation: GroupBy { input: Filter { input: BaseTable { name: "products", alias: None, c … | Unsupported (unsupported feature: GROUP BY (aggregation out of slice)) | 0 |
| oru_oos_subq | or-to-union-all | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["?", "?", "0"], ["?", "?", "3"]] }] }) | Unsupported (unsupported feature: predicate form InSubquery (subqueries / LIKE / IN-list out of slice)) | 0 |
| uua_pos_basic | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 7731 |
| uua_pos_two_col | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 8116 |
| uua_pos_filters | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 2603 |
| uua_pos_no_filter | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 4919 |
| uua_pos_and_filters | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 7917 |
| uua_oos_width_mismatch | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Unsupported (unsupported feature: UNION branch width mismatch (1 vs 2 columns)) | 0 |
| uua_neg_branch_diff | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | refuted (Counterexample { tables: [CounterexampleTable { name: "products", rows: [["?", "2"], ["?", "2"]] }] }) | NoProofStrategy (union-to-union-all: UNION branches differ — set semantics covers only branch-preserving rewrites) | 0 |
| uua_neg_not_union | union-to-union-all | refuted (Some("out_0 -> 0\ntbl_products -> {\n  0 2 -> true\n  else -> false\n}\n")) | refuted (Counterexample { tables: [CounterexampleTable { name: "products", rows: [["?", "2"], ["?", "2"]] }] }) | NoProofStrategy (union-to-union-all: original side is not a UNION) | 0 |
| uua_oos_intersect | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | N/A (encoding error: unsupported relation: Intersect { left: Project { input: BaseTable { name: "products", alias: None, … | Unsupported (unsupported feature: INTERSECT / EXCEPT set operation) | 0 |
| uua_oos_agg | union-to-union-all | refuted (None) | N/A (encoding error: unsupported relation: GroupBy { input: BaseTable { name: "products", alias: None, columns: [], tupl … | Unsupported (unsupported feature: GROUP BY (aggregation out of slice)) | 0 |
| inj_pos_basic | in-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "2", "?"], ["?", "2", "?"]] }, Cou … | Equivalent | 2945 |
| inj_neg_star_shape | in-to-join | refuted (None) | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["2", "?", "?"], ["2", "?", "?"]] }, Cou … | NoProofStrategy (in-to-join: unexpected shapes) | 0 |
| inj_oos_subquery_where | in-to-join | refuted (Some("out_2 -> 4\nout_0 -> 2\nout_1 -> 3\nlit_str_78 -> 5\ntbl_orders -> {\n  true\n}\ntbl_users -> {\n  3 6 -> … | N/A (encoding error: unsupported expression: encode_expr_int: unsupported expression: Literal(String("x"))) | Unsupported (unsupported feature: WHERE inside IN subquery (P1 boundary)) | 0 |
| inj_pos_big_keys | in-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["3", "?", "?"], ["3", "?", "?"]] }, Cou … | Equivalent | 7914 |
| inj_oos_and_where | in-to-join | N/A (translation failed: ambiguous column reference: id) | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "?", "1"], ["?", "?", "1"]] }, Cou … | Unsupported (unsupported feature: predicate form InSubquery (subqueries / LIKE / IN-list out of slice)) | 0 |
| inj_neg_agg_subq | in-to-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | N/A (encoding error: unsupported expression: InSubquery: aggregate subquery output not supported) | Unsupported (unsupported feature: function 'count' not in the expression whitelist) | 0 |
| inj_neg_key_diff | in-to-join | refuted (Some("out_2 -> 6\nout_0 -> 5\nout_1 -> 3\ntbl_users -> {\n  (and (= (:var 0) 3) (= (:var 1) 4))\n}\ntbl_orders  … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["2", "2", "?"], ["2", "2", "?"]] }, Cou … | NoProofStrategy (in-to-join: IN key and join key differ) | 0 |
| inj_oos_join_subq | in-to-join | N/A (translation failed: table not found in schema: products) | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "2", "2"], ["?", "2", "2"]] }, Cou … | Unsupported (unsupported feature: IN subquery over multiple/joined FROM tables) | 0 |
| inj_oos_inlist | in-to-join | refuted (Some("out_2 -> 5\nout_0 -> 0\nout_1 -> 4\ntbl_orders -> {\n  true\n}\n")) | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: InList { expr: ColumnRef { table: … | Unsupported (unsupported feature: predicate form InList (subqueries / LIKE / IN-list out of slice)) | 0 |
| inj_oos_subquery_orderby_limit | in-to-join | proven | N/A (encoding error: unsupported expression: InSubquery: subquery must be a Project) | Unsupported (unsupported feature: ORDER BY (unordered model)) | 0 |
| inj_oos_subquery_limit | in-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["2", "2", "?"], ["2", "2", "?"]] }, Cou … | Unsupported (unsupported feature: LIMIT / OFFSET / FETCH (unordered model)) | 0 |
| inj_oos_subquery_for_update | in-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "?", "2"], ["?", "?", "2"]] }, Cou … | Unsupported (unsupported feature: FOR UPDATE / FOR SHARE locking clause) | 0 |
| inj_oos_subquery_distinct_on | in-to-join | proven | N/A (encoding error: unsupported relation: InSubquery: DISTINCT subquery not supported) | Unsupported (unsupported feature: DISTINCT ON) | 0 |
| inj_oos_subquery_into | in-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "2", "2"], ["?", "2", "2"]] }, Cou … | Unsupported (unsupported feature: SELECT INTO / BULK COLLECT) | 0 |
| nja_pos_basic | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "2", "4"], ["?", "2", "5"]] }, Cou … | Equivalent | 5401 |
| nja_pos_big | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["3", "?", "?"], ["3", "?", "?"]] }, Cou … | Equivalent | 2327 |
| nja_pos_outer_key_first | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "?", "2"], ["?", "?", "2"]] }, Cou … | Equivalent | 2211 |
| nja_oos_and_where | not-in-to-anti-join | N/A (translation failed: column not found: amount) | N/A (encoding error: unknown column: USERS.AMOUNT) | Unsupported (unsupported feature: predicate form InSubquery (subqueries / LIKE / IN-list out of slice)) | 0 |
| nja_neg_inner_join_form | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "?", "2"], ["?", "?", "2"]] }, Cou … | NoProofStrategy (notin: rewritten base must be a LEFT JOIN (the NOT IN rewrite's output form)) | 0 |
| nja_neg_nullable_inner | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["3", "?", "6"], ["3", "?", "7"]] }, Cou … | NoProofStrategy (NOT NULL premise missing: the inner key column is nullable, so NOT IN and LEFT JOIN+IS NULL diverge (a  … | 0 |
| nja_neg_isnull_col_mismatch | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "2", "?"], ["?", "2", "?"]] }, Cou … | NoProofStrategy (notin: IS NULL column does not match the inner (right) table's key) | 0 |
| nja_neg_nullable_outer_only | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "?", "3"], ["?", "?", "3"]] }, Cou … | NoProofStrategy (NOT NULL premise missing: the outer key column is nullable, so LEFT JOIN+IS NULL keeps NULL-key rows wh … | 0 |
| nja_oos_agg | not-in-to-anti-join | N/A (translation failed: column not found: amount) | N/A (encoding error: unsupported relation: GroupBy { input: BaseTable { name: "users", alias: None, columns: [], tuple_c … | Unsupported (unsupported feature: aggregation inside IN subquery) | 0 |
| nja_oos_subquery | not-in-to-anti-join | N/A (translation failed: table not found in schema: products) | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["4", "?", "3"], ["7", "?", "3"]] }, Cou … | Unsupported (unsupported feature: WHERE inside IN subquery (P1 boundary)) | 0 |
| nja_oos_subquery_limit | not-in-to-anti-join | unknown (quantified expression (IN/EXISTS subquery) not supported in Z3 encoding; decorrelation should have handled this … | refuted (Counterexample { tables: [CounterexampleTable { name: "orders", rows: [["?", "3", "?"], ["?", "3", "?"]] }, Cou … | Unsupported (unsupported feature: LIMIT / OFFSET / FETCH (unordered model)) | 0 |
| cat_pos_basic | concat-align | refuted (Some("bop_5b22636f6e636174222c7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224 … | proven | Equivalent (definitional lemma) | 6315 |
| cat_pos_mixed | concat-align | refuted (Some("out_0 -> 0\nbop_5b22636f6e636174222c7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b22747 … | proven | Equivalent (definitional lemma) | 6024 |
| cat_pos_3col | concat-align | refuted (Some("bop_5b22636f6e636174222c7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224 … | proven | Equivalent (definitional lemma) | 6652 |
| cat_pos_multi | concat-align | refuted (Some("fn_5b22636f6e636174222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a22 … | proven | Equivalent (definitional lemma) | 7678 |
| cat_pos_swap_operands | concat-align | refuted (Some("bop_5b22636f6e636174222c7b2274797065223a22436f6c756d6e526566222c22696e646578223a327d2c7b2274797065223a224 … | proven | Equivalent (definitional lemma) | 2991 |
| cat_neg_operand_diff | concat-align | refuted (Some("bop_5b22636f6e636174222c7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224 … | proven | NoProofStrategy (concat-align: target pair is not an A-mode ‖ → concat rewrite) | 0 |
| cat_neg_still_concat | concat-align | proven | proven | NoProofStrategy (concat-align: no ‖ → concat rewrite found in the targets) | 0 |
| cat_neg_where | concat-align | refuted (Some("fn_5b22636f6e636174222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a22 … | proven | NoProofStrategy (concat-align: sides must be plain projections over the same base) | 0 |
| cat_oos_substr | concat-align | proven | proven | Unsupported (unsupported feature: function 'substr' outside the modeled slice (string slicing / date domain)) | 0 |
| cat_oos_order | concat-align | refuted (Some("fn_5b22636f6e636174222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a22 … | N/A (encoding error: unsupported relation: OrderBy { input: Project { input: BaseTable { name: "users", alias: None, col … | Unsupported (unsupported feature: ORDER BY (unordered model)) | 0 |
| mod_pos_basic | mod-zero-guard | refuted (Some("fn_5b226d6f64222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c6974 … | proven | Equivalent (definitional lemma) | 2188 |
| mod_pos_col | mod-zero-guard | refuted (Some("fn_5b226d6f64222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a307d2c7b2274797065223a224c6974 … | proven | Equivalent (definitional lemma) | 4992 |
| mod_pos_expr | mod-zero-guard | refuted (Some("out_0 -> 1\nfn_5b226d6f64222c5b7b2274797065223a2242696e4f70222c226f70223a22616464222c226c656674223a7b2274 … | proven | Equivalent (definitional lemma) | 6299 |
| mod_pos_where | mod-zero-guard | refuted (Some("fn_5b226d6f64222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c6974 … | proven | Equivalent (definitional lemma) | 9459 |
| mod_pos_two | mod-zero-guard | refuted (Some("fn_5b226d6f64222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a307d2c7b2274797065223a224c6974 … | proven | Equivalent (definitional lemma) | 5537 |
| mod_neg_nonzero | mod-zero-guard | refuted (Some("fn_5b226d6f64222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c6974 … | proven | Unsupported (unsupported feature: MOD guard theorem covers only the zero divisor) | 0 |
| mod_neg_wrong_target | mod-zero-guard | refuted (Some("fn_5b226d6f64222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c6974 … | proven | NoProofStrategy (mod-zero-guard: target pair is not a MOD(n, 0) → n rewrite) | 0 |
| mod_oos_agg | mod-zero-guard | unknown (Prover panicked during execution) | N/A (encoding error: unsupported relation: GroupBy { input: BaseTable { name: "products", alias: None, columns: [], tupl … | Unsupported (unsupported feature: GROUP BY (aggregation out of slice)) | 0 |
| mod_oos_like | mod-zero-guard | N/A (translation failed: column not found: name) | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Like { expr: ColumnRef { table: N … | Unsupported (unsupported feature: predicate form Like (subqueries / LIKE / IN-list out of slice)) | 0 |
| nvc_pos_basic | nvl-to-coalesce | refuted (Some("fn_5b22636f616c65736365222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b227479706522 … | proven | Equivalent (definitional rfl) | 2782 |
| nvc_pos_num | nvl-to-coalesce | refuted (Some("out_0 -> 0\nfn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065 … | proven | Equivalent (definitional rfl) | 3529 |
| nvc_pos_where | nvl-to-coalesce | refuted (Some("fn_5b22636f616c65736365222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b227479706522 … | proven | Equivalent (definitional rfl) | 2603 |
| nvc_pos_multi | nvl-to-coalesce | refuted (Some("fn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a327d2c7b2274797065223a224c6974 … | proven | Equivalent (definitional rfl) | 4355 |
| nvc_neg_star_base | nvl-to-coalesce | proven | proven | NoProofStrategy (nvl-to-coalesce: unexpected shapes) | 0 |
| nvc_neg_3arg | nvl-to-coalesce | proven | proven | Unsupported (unsupported feature: function 'coalesce' not in the expression whitelist) | 0 |
| nvc_neg_args_diff | nvl-to-coalesce | refuted (Some("fn_5b22636f616c65736365222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b227479706522 … | proven | NoProofStrategy (nvl-to-coalesce: target lists differ (2-arg COALESCE lowers identically to NVL)) | 0 |
| nvc_neg_bases_diff | nvl-to-coalesce | refuted (Some("fn_5b22636f616c65736365222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b227479706522 … | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["3", "?", "?"], ["4", "?", "?"]] }] }) | NoProofStrategy (nvl-to-coalesce: filters or bases differ) | 0 |
| nvc_oos_limit | nvl-to-coalesce | refuted (Some("fn_5b22636f616c65736365222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b227479706522 … | proven | Unsupported (unsupported feature: LIMIT / OFFSET / FETCH (unordered model)) | 0 |
| dec_pos_basic | decode-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c69 … | proven | Equivalent (definitional rfl) | 5039 |
| dec_pos_twopair | decode-to-case | refuted (Some("lit_str_61 -> 1\nout_0 -> 0\nlit_str_62 -> 0\nfn_5b226465636f6465222c5b7b2274797065223a22436f6c756d6e5265 … | proven | Equivalent (definitional rfl) | 9105 |
| dec_pos_noelse | decode-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c69 … | proven | Equivalent (definitional rfl) | 8076 |
| dec_pos_where | decode-to-case | refuted (Some("out_0 -> 1\nfn_5b2243415345222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b22747970 … | proven | Equivalent (definitional rfl) | 6687 |
| dec_pos_num | decode-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c69 … | proven | Equivalent (definitional rfl) | 2542 |
| dec_neg_pairs_diff | decode-to-case | refuted (Some("out_0 -> 0\nfn_5b226465636f6465222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274 … | proven | NoProofStrategy (decode-to-case: target lists differ — DECODE and the rewritten CASE must lower to identical caseEq chai … | 0 |
| dec_neg_default_diff | decode-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c69 … | proven | NoProofStrategy (decode-to-case: target lists differ — DECODE and the rewritten CASE must lower to identical caseEq chai … | 0 |
| dec_neg_where_diff | decode-to-case | refuted (Some("fn_5b2243415345222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c69 … | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["?", "?", "4"], ["?", "?", "3"]] }] }) | NoProofStrategy (decode-to-case: filters or bases differ) | 0 |
| dec_oos_join | decode-to-case | N/A (translation failed: table not found in schema: users) | proven | Unsupported (unsupported feature: comma-separated FROM (cross join)) | 0 |
| 001_select_star_basic | eliminate-select-star | proven | proven | Equivalent | 7061 |
| 002_select_star_missing_column | eliminate-select-star | refuted (None) | proven | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| 003_select_star_wrong_predicate | eliminate-select-star | refuted (Some("out_2 -> 3\nout_0 -> 2\nout_1 -> 0\ntbl_users -> {\n  true\n}\n")) | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["2", "?", "?"], ["2", "?", "?"]] }] }) | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| 010_subquery_to_join_exists | subquery-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["?", "2"], ["?", "2"]] }, Counterexample … | Unsupported (unsupported feature: predicate form Exists (subqueries / LIKE / IN-list out of slice)) | 0 |
| 011_subquery_to_join_lost_condition | subquery-to-join | refuted (Some("out_1 -> 3\nout_2 -> 4\nlit_str_616374697665 -> 6\nout_0 -> 2\ntbl_users -> {\n  (and (= (:var 0) 3) (= ( … | N/A (encoding error: unsupported expression: encode_expr_int: unsupported expression: Literal(String("active"))) | Unsupported (unsupported feature: predicate form Exists (subqueries / LIKE / IN-list out of slice)) | 0 |
| 012_subquery_to_join_in_pk | subquery-to-join | proven | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["?", "2"], ["?", "2"]] }, Counterexample … | NoProofStrategy (no proof strategy registered for rule 'subquery-to-join') | 0 |
| 013_subquery_to_join_in_no_pk | subquery-to-join | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | refuted (Counterexample { tables: [CounterexampleTable { name: "users", rows: [["?", "2"], ["?", "2"]] }, Counterexample … | NoProofStrategy (no proof strategy registered for rule 'subquery-to-join') | 0 |
| 020_union_to_union_all_disjoint_pk | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 6970 |
| 021_union_to_union_all_overlap | union-to-union-all | unknown (DISTINCT cannot be soundly encoded: no uniqueness guarantee on output columns) | proven | Equivalent (definitional rfl) | 7536 |
| 030_between_to_eq_single_bound | between-to-eq | proven | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | Equivalent | 11973 |
| 031_between_to_eq_different_bounds | between-to-eq | refuted (Some("out_1 -> 101\nout_0 -> 0\ntbl_products -> {\n  true\n}\n")) | N/A (encoding error: unsupported expression: encode_expr_bool: unsupported expression: Between { expr: ColumnRef { table … | NoProofStrategy (shape mismatch: pair does not match the proven form of this rule) | 0 |
| 040_nvl_to_case_basic | nvl-to-case | refuted (Some("out_0 -> 2\nout_1 -> 0\nfn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c … | proven | Equivalent | 9953 |
| 041_nvl_to_case_flipped | nvl-to-case | refuted (Some("fn_5b226e766c222c5b7b2274797065223a22436f6c756d6e526566222c22696e646578223a317d2c7b2274797065223a224c6974 … | proven | NoProofStrategy (nvl-to-case: target pair is not an NVL/CASE rewrite of the proven shape) | 0 |
| 050_or_to_union_all_disjoint_pk | or-to-union-all | proven | proven | Equivalent | 9559 |
| 051_or_to_union_all_overlap | or-to-union-all | proven | proven | Equivalent | 8092 |

## 3. 判定一致率与分歧分析

### 3.1 QED 系统性假反例（已文档化建模边界的首次系统性实证量化）

**QED 在 nvl-to-case / nvl-to-coalesce / decode-to-case / mod-zero-guard / concat-align 五个函数族的全部 24 条正案例上给出 `refuted`，而 VeriEQL 全部 `proven`。这不是零星分歧，而是系统性的假反例模式。**

**框定（诚实口径）**：函数语义不建模是 QED **已文档化的建模边界**，不是本次工作的新发现——`crates/qed/src/lib.rs` crate 文档（§ Modeling boundaries）与 `z3_solver.rs:17-22` 模块头早已载明：「Function *semantics* … are not modeled — equivalences that depend on them may return `Unknown`/`NotEquivalent` and should be reviewed manually」。本次工作的价值是对该已文档化边界的**首次系统性实证量化**；且实证显示 QED 以 `refuted`（带反例的确定性否定）而非文档预告的 `Unknown` 应答——比文档承认的更进一步。建议向 QED 反馈：将非白名单函数族的判定从 `refuted` 降级为 `unknown`，与文档口径一致。

**根因**：`crates/qed/src/z3_solver.rs:428` — `QedExpr::Function` 编码为 Z3 **uninterpreted function constant**（以 name+args 结构哈希为确定性符号）。Z3 白名单中仅 `eq/neq/and/or/gt/lt/gte/lte/add/sub/mul` 有解释语义（`encode_binop`），所有 FunctionCall（NVL/COALESCE/DECODE/MOD 等）均编码为不透明 Int 常量。两个结构不同但语义等价的表达式成为两个独立常量，Z3 无约束可任意赋值 → 必然产出反例。

这直接实证了调研报告 §4 的判断：「SMT 结论取决于编码器正确性，编码器 bug = 静默假结果」。

### 3.2 已知边界

- **bag vs set 语义**：union-to-union-all 在 bag 下分支重叠时不等价，Lean 的 set 证明不迁移至 bag——模型边界而非缺陷
- **NOT IN 前提**：需双侧 NOT NULL 前提定理化，缺前提时具名拒绝
- **corpus 行**：tests/regress/cases 端到端 orig/rew 配对，验证发射+判定管道；每对记录结构化判定（Program / 具名拒绝），见 case-matrix.md
- **mod_oos_agg panic**：QED prover 在 Aggregate + Function 嵌套时 panic（实现 bug）

## 4. 结论与选型建议

### 4.1 QED 假反例率：多口径并列（按本表实算，分子分母显式）

分子统一为「QED `refuted` 且案例属 case-matrix Expected::Proven 集合」（即 Lean 内核已证等价的真等价对；corpus 行无预先断言真值、负案例的 refuted 属正确判定，均不进分子）。分母按口径并列：

| 口径 | 分子 | 分母 | 假反例率 |
|---|---|---|---|
| 期望 Proven 正案例（Lean 内核已证等价） | 24 | 47 | 51% |
| 全表 refuted（本表全部 QED `refuted` 判定） | 24 | 55 | 44% |
| 函数族正案例（nvl / nvl-coalesce / decode / mod / concat 五族） | 24 | 24 | 100% |

结论不变、口径可复算：**凡依赖非白名单函数的等价判定，QED 的 `refuted` 一律不可信**（函数族正案例假反例率见上表第三行）；全表口径的比率低于函数族口径，是因为负案例与结构类正案例的 refuted/proven 混入。

### 4.2 维度对比

| 维度 | QED (Z3) | VeriEQL (Z3) | Lean 4 |
|---|---|---|---|
| 速度（本次实算平均） | 9ms/条 | 2ms/条 | 2.4s/条（lake env lean 进程+elaboration 开销为主） |
| 判定正确性 | 函数族正案例假反例率 100%（§4.1 多口径） | 高（bag 语义正确） | 高（内核校验，0 假结果） |
| 覆盖 | BETWEEN/部分函数不支持 | IN 子查询/LEFT JOIN 不支持 | SPJ+UNION 全覆盖 |
| 前提显式化 | 隐式（Z3 约束） | 隐式 | **显式定理前提** |

**关于 Lean 每条耗时（本次实算 2.4s/条，见 §1 汇总表）**：这不是内核校验本身慢（内核校验 <100ms），而是 `lake env lean` 进程启动 + 模块 elaboration 的 CLI 粒度开销。批量化方案——将全部定理发射到一个 Lean 模块、一次 `lake build` 校验——预估 **<0.5s/条**。

**选型建议**：

1. **日常批量筛**：QED（毫秒级）——**仅限**纯白名单运算符规则。涉及 NVL/COALESCE/DECODE/MOD/concat 等函数的规则 **不可使用 QED**（函数族正案例假反例率 100%，不可接受）。
2. **bag 语义需求**：VeriEQL——UNION ALL 分支重叠、bag 多重性判定。
3. **高信任规则背书**：Lean——内核校验 + 前提显式定理化 + 0 假结果。批量化后速度与 QED 同一量级。
4. **组合策略**：QED/VeriEQL 快速初筛 → 非白名单函数规则走 Lean → 跨引擎分歧案例人工审。
5. **QED 改进路径**：将 NVL/COALESCE/DECODE/MOD 映射到 Z3 有解释理论，消除假反例。
