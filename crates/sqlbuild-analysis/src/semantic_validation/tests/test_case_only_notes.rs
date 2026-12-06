use std::collections::HashMap;

use crate::semantic_validation::models::{CatalogInput, Columns, DiagnosticRow, ProjectCatalog};
use crate::semantic_validation::tests::test_types::CaseOnlyNoteTestCase;

#[test]
fn given_a_declared_column_differing_only_in_case_when_a_model_reads_it_then_b002_gives_both_spellings()
 {
    let test_cases = [
        CaseOnlyNoteTestCase {
            description: "Snowflake: a quoted lower-case declaration read in upper case names both spellings",
            dialect: "snowflake",
            declared: "\"x_return_rate:mean\"",
            sql: "SELECT \"X_RETURN_RATE:MEAN\" FROM totals",
            expected_messages: &[
                "Unknown column 'X_RETURN_RATE:MEAN' in table 'totals' (context: SELECT); 'totals' declares \
                 'x_return_rate:mean', which differs from 'X_RETURN_RATE:MEAN' only in case, \
                 and quoted names keep their case; declare the column as the warehouse stores it",
            ],
        },
        CaseOnlyNoteTestCase {
            description: "Snowflake: the declaration as stored resolves",
            dialect: "snowflake",
            declared: "\"X_RETURN_RATE:MEAN\"",
            sql: "SELECT \"X_RETURN_RATE:MEAN\" FROM totals",
            expected_messages: &[],
        },
        CaseOnlyNoteTestCase {
            description: "a column no declaration spells in any case keeps the plain message",
            dialect: "snowflake",
            declared: "\"x_return_rate:mean\"",
            sql: "SELECT \"RETURN\" FROM totals",
            expected_messages: &["Unknown column 'RETURN' in table 'totals' (context: SELECT)"],
        },
    ];
    for test_case in test_cases {
        let catalog = ProjectCatalog::new(CatalogInput {
            dialect: test_case.dialect.to_owned(),
            quoted_ignore_case: false,
            known_functions: Vec::new(),
            known_types: Vec::new(),
            relations: HashMap::from([(
                "totals".to_owned(),
                Columns(vec![(
                    test_case.declared.to_owned(),
                    Some("DOUBLE".to_owned()),
                )]),
            )]),
        })
        .expect("the dialect is known");
        let rows: Vec<Vec<DiagnosticRow>> = catalog
            .binding_results(vec![(
                test_case.sql.to_owned(),
                vec![("totals".to_owned(), true)],
                HashMap::new(),
            )])
            .expect("the model binds");
        let messages: Vec<&str> = rows[0]
            .iter()
            .filter(|row| row.code == "B002")
            .map(|row| row.message.as_str())
            .collect();
        assert_eq!(
            messages, test_case.expected_messages,
            "{}",
            test_case.description
        );
    }
}
