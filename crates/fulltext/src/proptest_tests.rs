//! Property-based тесты для full-text движка

#[cfg(test)]
#[allow(clippy::module_inception)]
mod proptest_tests {
    use crate::boolean_query::{BooleanQueryNode, BooleanQueryParser};
    use proptest::prelude::*;
    use std::collections::HashSet;

    fn term_strategy() -> impl Strategy<Value = String> {
        prop::string::string_regex("[a-z][a-z0-9_]{0,15}")
            .unwrap()
            .prop_filter("reserved boolean keyword", |s| {
                !matches!(s.as_str(), "or" | "and" | "not")
            })
    }

    fn distinct_term_pair() -> impl Strategy<Value = (String, String)> {
        (term_strategy(), term_strategy()).prop_filter("distinct terms", |(a, b)| a != b)
    }

    proptest! {
        #[test]
        fn prop_parse_never_panics(input in ".*") {
            let _ = BooleanQueryParser::parse(&input);
        }

        #[test]
        fn prop_implicit_and_preserves_terms(
            terms in prop::collection::vec(term_strategy(), 1..8)
        ) {
            let query = terms.join(" ");
            let ast = BooleanQueryParser::parse(&query).expect("valid implicit AND query");
            let parsed_terms: HashSet<_> = ast.get_terms().into_iter().collect();
            for term in &terms {
                prop_assert!(parsed_terms.contains(term), "missing term {term} in {parsed_terms:?}");
            }
        }

        #[test]
        fn prop_or_query_structure(
            (left, right) in distinct_term_pair()
        ) {
            let query = format!("{left} OR {right}");
            let ast = BooleanQueryParser::parse(&query).expect("valid OR query");
            prop_assert!(matches!(ast, BooleanQueryNode::Or(_, _)));
        }

        #[test]
        fn prop_not_at_start(
            term in term_strategy()
        ) {
            let query = format!("NOT {term}");
            let ast = BooleanQueryParser::parse(&query).expect("valid NOT query");
            prop_assert!(matches!(ast, BooleanQueryNode::Not(_)));
        }
    }
}
