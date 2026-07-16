//! Property-based тесты для API (SQL parse → AST)

#[cfg(test)]
#[allow(clippy::module_inception)]
mod proptest_tests {
    use crate::query_builder::{build_ast, QueryAst};
    use crate::sql::parse_sql;
    use proptest::prelude::*;

    fn identifier_strategy() -> impl Strategy<Value = String> {
        prop::string::string_regex("[a-z][a-z0-9_]{0,12}").unwrap()
    }

    fn simple_select_strategy() -> impl Strategy<Value = String> {
        (
            prop::collection::vec(identifier_strategy(), 1..4),
            identifier_strategy(),
        )
            .prop_map(|(columns, table)| format!("SELECT {} FROM {}", columns.join(", "), table))
    }

    proptest! {
        #[test]
        fn prop_parse_sql_never_panics(input in ".*") {
            let _ = parse_sql(&input);
        }

        #[test]
        fn prop_simple_select_builds_ast(sql in simple_select_strategy()) {
            let statement = parse_sql(&sql).expect("simple SELECT should parse");
            let ast = build_ast(&statement).expect("AST build should succeed");
            prop_assert!(matches!(ast, QueryAst::Select(_)));
        }

        #[test]
        fn prop_build_ast_idempotent(sql in simple_select_strategy()) {
            let statement = parse_sql(&sql).expect("parse");
            let ast1 = build_ast(&statement).expect("build 1");
            let ast2 = build_ast(&statement).expect("build 2");
            prop_assert_eq!(format!("{:?}", ast1), format!("{:?}", ast2));
        }
    }
}
