use crate::models::{DiscoveryFailure, FailureKind};
use crate::project_validation::main::validate_project_inputs::validate_project_inputs;
use crate::project_validation::models::{
    CsvSettings, NodeKind, ProjectFacts, SeedFileFact, SourceFact, SourceFileFact,
    ValidationFailure,
};
use crate::project_validation::tests::helpers::{
    collision, model, model_at, named, node, on, path_default_facts, seed_header_outcome,
    validation_outcome,
};
use crate::project_validation::tests::test_types::{
    SeedHeaderTestCase, SourceIdentityHelpTestCase, ValidationTestCase, failure,
};

#[test]
fn given_discovered_facts_when_validating_then_reports_python_first_conflict() {
    let test_cases = [
        ValidationTestCase {
            description: "a valid project passes",
            facts: ProjectFacts {
                models: vec![model("orders"), model("customers")],
                ..ProjectFacts::default()
            },
            expected_failure: Ok(()),
        },
        ValidationTestCase {
            description: "a non-canonical model identity is rejected first",
            facts: ProjectFacts {
                models: vec![model("Orders"), model("_chain_")],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::ResourceIdentity,
                "Invalid model identity 'Orders' in sql/models/Orders.sql; use snake_case 'orders'",
            ),
        },
        ValidationTestCase {
            description: "a reserved model name fails its identity check first",
            facts: ProjectFacts {
                models: vec![model("_chain_")],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::ResourceIdentity,
                "Invalid model identity '_chain_' in sql/models/_chain_.sql; use snake_case 'chain'",
            ),
        },
        ValidationTestCase {
            description: "two sources files declare loads of one name",
            facts: ProjectFacts {
                sources: vec![
                    SourceFileFact {
                        path: "sql/sources/shop.yml".to_owned(),
                        entries: Vec::new(),
                        loads: vec!["shop".to_owned()],
                    },
                    SourceFileFact {
                        path: "sql/sources/more_shop.yml".to_owned(),
                        entries: Vec::new(),
                        loads: vec!["shop".to_owned()],
                    },
                ],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Conflict,
                "Duplicate load 'shop' in sql/sources/shop.yml and sql/sources/more_shop.yml; \
                 load names are unique across the project",
            ),
        },
        ValidationTestCase {
            description: "a sources file lists two loads of one name",
            facts: ProjectFacts {
                sources: vec![SourceFileFact {
                    path: "sql/sources/shop.yml".to_owned(),
                    entries: Vec::new(),
                    loads: vec!["shop".to_owned(), "lake".to_owned(), "shop".to_owned()],
                }],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Conflict,
                "Duplicate load 'shop' in sql/sources/shop.yml and sql/sources/shop.yml; \
                 load names are unique across the project",
            ),
        },
        ValidationTestCase {
            description: "a load and a model share a name",
            facts: ProjectFacts {
                models: vec![model("shop")],
                sources: vec![SourceFileFact {
                    path: "sql/sources/shop.yml".to_owned(),
                    entries: Vec::new(),
                    loads: vec!["shop".to_owned()],
                }],
                ..ProjectFacts::default()
            },
            expected_failure: collision(
                "Project resource name 'shop' is declared as both model in sql/models/shop.sql \
                 and load in sql/sources/shop.yml",
                "",
            ),
        },
        ValidationTestCase {
            description: "a source and a model share a logical relation name",
            facts: ProjectFacts {
                models: vec![model("orders")],
                sources: vec![SourceFileFact {
                    path: "sql/sources/shop.yml".to_owned(),
                    entries: vec![SourceFact {
                        name: "orders".to_owned(),
                        ..SourceFact::default()
                    }],
                    loads: Vec::new(),
                }],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Conflict,
                "Logical relation name 'orders' is declared as both model in sql/models/orders.sql \
                 and source in sql/sources/shop.yml",
            ),
        },
        ValidationTestCase {
            description: "an asset cycle names its path",
            facts: ProjectFacts {
                nodes: vec![
                    node(NodeKind::Asset, "extract", vec![on(1, "load")]),
                    node(NodeKind::Asset, "load", vec![on(0, "extract")]),
                ],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Conflict,
                "Python node dependency cycle detected: extract -> load -> extract",
            ),
        },
        ValidationTestCase {
            description: "a check depending on a check",
            facts: ProjectFacts {
                nodes: vec![
                    node(NodeKind::Check, "first", Vec::new()),
                    node(NodeKind::Check, "second", vec![on(0, "first")]),
                ],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Conflict,
                "Check 'second' depends on another check; checks may depend on loaders, \
                 assets, models, sources, and seeds only",
            ),
        },
        ValidationTestCase {
            description: "an undeclared seed CSV",
            facts: ProjectFacts {
                seeds: vec![SeedFileFact {
                    file: named("countries", "sql/seeds/countries.csv"),
                    absolute_path: "/missing/seeds/countries.csv".to_owned(),
                }],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Seed,
                "Seed CSV sql/seeds/countries.csv has no matching declaration for seed 'countries' \
                 under sql/seeds/**/*.yml",
            ),
        },
        ValidationTestCase {
            description: "an unmatched path default lists known folders",
            facts: ProjectFacts {
                models: vec![model_at("orders", "sql/models/marts/orders.sql")],
                path_default_keys: vec!["staging".to_owned()],
                ..ProjectFacts::default()
            },
            expected_failure: failure(
                FailureKind::Conflict,
                "path_defaults['staging'] does not match any model paths. Known model folders \
                 include: marts",
            ),
        },
        ValidationTestCase {
            description: "a path default matching only undiscovered project models passes",
            facts: ProjectFacts {
                models: vec![model_at("orders", "sql/models/marts/orders.sql")],
                path_default_keys: vec!["staging".to_owned()],
                project_model_paths: Some(vec![
                    "sql/models/marts/orders.sql".to_owned(),
                    "sql/models/staging/customers.sql".to_owned(),
                ]),
                ..ProjectFacts::default()
            },
            expected_failure: Ok(()),
        },
        ValidationTestCase {
            description: "accepts Windows-style model paths that match path defaults",
            facts: path_default_facts(&["sql\\models\\staging\\orders.sql"], &["staging"]),
            expected_failure: Ok(()),
        },
        ValidationTestCase {
            description: "accepts recursive glob matching nested staging prefix",
            facts: path_default_facts(
                &["sql/models/commerce/partner_feed/staging/orders.sql"],
                &["commerce/**/staging"],
            ),
            expected_failure: Ok(()),
        },
        ValidationTestCase {
            description: "accepts recursive glob matching zero segments",
            facts: path_default_facts(
                &["sql/models/commerce/staging/orders.sql"],
                &["commerce/**/staging"],
            ),
            expected_failure: Ok(()),
        },
        ValidationTestCase {
            description: "counts broad glob as matched when a literal wins selection",
            facts: path_default_facts(
                &["sql/models/commerce/partner_feed/staging/orders.sql"],
                &["commerce/**/staging", "commerce/partner_feed/staging"],
            ),
            expected_failure: Ok(()),
        },
        ValidationTestCase {
            description: "rejects recursive glob matching no model paths",
            facts: path_default_facts(
                &["sql/models/commerce/partner_feed/marts/orders.sql"],
                &["commerce/**/staging"],
            ),
            expected_failure: failure(
                FailureKind::Conflict,
                "path_defaults['commerce/**/staging'] does not match any model paths. Known \
                 model folders include: commerce/partner_feed/marts",
            ),
        },
        ValidationTestCase {
            description: "rejects equally specific matching globs during discovery",
            facts: path_default_facts(
                &["sql/models/commerce/eu/staging/orders.sql"],
                &["commerce/*/staging", "commerce/eu/*"],
            ),
            expected_failure: failure(
                FailureKind::Conflict,
                "Model path 'commerce/eu/staging/orders.sql' matches equally specific \
                 path_defaults keys: 'commerce/*/staging', 'commerce/eu/*'.",
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            validation_outcome(&test_case.facts),
            test_case.expected_failure,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_seed_csv_headers_when_validating_then_reports_python_tuple_reprs() {
    let skipping = || CsvSettings {
        skipinitialspace: Some(true),
        ..CsvSettings::default()
    };
    let test_cases = [
        SeedHeaderTestCase {
            description: "a matching header passes",
            csv_text: "code,label\nGB,United Kingdom\n",
            declared_columns: &["code", "label"],
            csv: CsvSettings::default(),
            expected_failure: Ok(()),
        },
        SeedHeaderTestCase {
            description: "an extra column shows both tuples",
            csv_text: "code,label\nGB,United Kingdom\n",
            declared_columns: &["code"],
            csv: CsvSettings::default(),
            expected_failure: failure(
                FailureKind::Seed,
                "sql/seeds/countries.csv header ('code', 'label') does not match declared seed \
                 columns ('code',) for 'countries'",
            ),
        },
        SeedHeaderTestCase {
            description: "a quoted header passes, as the seed loaders read it",
            csv_text: "\"code\",\"label\"\nGB,United Kingdom\n",
            declared_columns: &["code", "label"],
            csv: CsvSettings::default(),
            expected_failure: Ok(()),
        },
        SeedHeaderTestCase {
            description: "a quoted header naming other columns still fails",
            csv_text: "\"code\",\"name\"\nGB,United Kingdom\n",
            declared_columns: &["code", "label"],
            csv: CsvSettings::default(),
            expected_failure: failure(
                FailureKind::Seed,
                "sql/seeds/countries.csv header ('code', 'name') does not match declared seed \
                 columns ('code', 'label') for 'countries'",
            ),
        },
        SeedHeaderTestCase {
            description: "a header padded with spaces names the padded columns and skipinitialspace",
            csv_text: "code, label,  region\nGB, United Kingdom, Europe\n",
            declared_columns: &["code", "label", "region"],
            csv: CsvSettings::default(),
            expected_failure: failure(
                FailureKind::Seed,
                "sql/seeds/countries.csv header has leading spaces before columns 'label', \
                 'region'; to read the names without them, add this to seed 'countries' in \
                 sql/seeds/countries.yml:\n            csv_settings:\n              \
                 skipinitialspace: true",
            ),
        },
        SeedHeaderTestCase {
            description: "the padded header passes once the seed skips initial space",
            csv_text: "code, label,  region\nGB, United Kingdom, Europe\n",
            declared_columns: &["code", "label", "region"],
            csv: skipping(),
            expected_failure: Ok(()),
        },
        SeedHeaderTestCase {
            description: "a space inside quotes stays, so skipinitialspace is not suggested again",
            csv_text: "code, \" label\", region\nGB, United Kingdom, Europe\n",
            declared_columns: &["code", "label", "region"],
            csv: skipping(),
            expected_failure: failure(
                FailureKind::Seed,
                "sql/seeds/countries.csv header ('code', ' label', 'region') does not match \
                 declared seed columns ('code', 'label', 'region') for 'countries'",
            ),
        },
        SeedHeaderTestCase {
            description: "a duplicate header column",
            csv_text: "code,code\n",
            declared_columns: &["code", "code"],
            csv: CsvSettings::default(),
            expected_failure: failure(
                FailureKind::Seed,
                "sql/seeds/countries.csv contains duplicate CSV header column 'code'",
            ),
        },
        SeedHeaderTestCase {
            description: "an empty file has no header row",
            csv_text: "",
            declared_columns: &["code"],
            csv: CsvSettings::default(),
            expected_failure: failure(
                FailureKind::Seed,
                "sql/seeds/countries.csv must contain a CSV header row",
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            seed_header_outcome(
                test_case.csv_text,
                test_case.declared_columns,
                test_case.csv,
            ),
            test_case.expected_failure,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_source_outside_snake_case_when_validating_then_help_names_where_its_lower_case_name_reaches_the_table()
 {
    let test_cases = [
        SourceIdentityHelpTestCase {
            description: "an upper-case name: Snowflake folds the lower-case name to it too",
            name: "ORDER_TOTALS",
            expected_message: "Invalid source identity 'ORDER_TOTALS' in sql/sources/shop.yml; use snake_case 'order_totals'",
            expected_help: "Rename the authored identity and update its references, selectors, and integration keys. SQLBuild does not silently normalize resource identities. Double underscores remain valid. A source named 'order_totals' still reads, and loads into, an existing table 'ORDER_TOTALS' where the warehouse resolves both names to one table, as DuckDB and Snowflake do.",
        },
        SourceIdentityHelpTestCase {
            description: "a mixed-case name: Snowflake folds the lower-case name to ORDERTOTALS, not to it",
            name: "OrderTotals",
            expected_message: "Invalid source identity 'OrderTotals' in sql/sources/shop.yml; use snake_case 'order_totals'",
            expected_help: "Rename the authored identity and update its references, selectors, and integration keys. SQLBuild does not silently normalize resource identities. Double underscores remain valid. A source named 'ordertotals' still reads, and loads into, an existing table 'OrderTotals' where the warehouse resolves both names to one table, as DuckDB does.",
        },
    ];
    for test_case in test_cases {
        let facts = ProjectFacts {
            sources: vec![SourceFileFact {
                path: "sql/sources/shop.yml".to_owned(),
                entries: vec![SourceFact {
                    name: test_case.name.to_owned(),
                    managed: true,
                    loader: None,
                }],
                loads: Vec::new(),
            }],
            ..ProjectFacts::default()
        };
        assert_eq!(
            validate_project_inputs(&facts),
            Err(ValidationFailure::Discovery(DiscoveryFailure {
                kind: FailureKind::ResourceIdentity,
                message: test_case.expected_message.to_owned(),
                help: Some(test_case.expected_help.to_owned()),
            })),
            "{}",
            test_case.description
        );
    }
}
