use crate::assembly::target_checks::errors::TargetError;
use crate::assembly::target_checks::main::clashing_catalog::clashing_catalog;
use crate::assembly::target_checks::main::duckdb_catalogs::duckdb_catalogs;
use crate::assembly::target_checks::main::explicit_write_schema::explicit_write_schema;
use crate::assembly::target_checks::main::first_duplicate_relation::first_duplicate_relation;
use crate::assembly::target_checks::main::first_shared_namespace::first_shared_namespace;
use crate::assembly::target_checks::main::target_error_message::target_error_message;
use crate::assembly::target_checks::models::{
    AttachedDatabase, CaseCollision, Catalog, CatalogOrigin, CatalogSchemaClash, DuplicateRelation,
    LoaderCollision, MissingParts, WrittenRelation,
};
use crate::assembly::target_checks::tests::helpers::owned;
use crate::assembly::target_checks::tests::test_types::{
    CatalogNamesTestCase, ClashingCatalogTestCase, DuplicateRelationTestCase, MessageTestCase,
    NamespaceTestCase, SchemaTestCase,
};

#[test]
fn given_target_error_when_formatting_then_matches_python_message() {
    let test_cases = [
        MessageTestCase {
            description: "a seed missing both parts",
            error: TargetError::MissingParts(MissingParts {
                adapter_name: "snowflake".to_owned(),
                resource_kind: "seed".to_owned(),
                resource_name: "products".to_owned(),
                database: None,
                schema: None,
            }),
            expected_message: "snowflake execution requires explicit target database, schema. seed 'products' resolved to database=None schema=None. Set them in the model config, the environment config, or the project defaults.",
        },
        MessageTestCase {
            description: "a model missing its schema, with a quoted database",
            error: TargetError::MissingParts(MissingParts {
                adapter_name: "bigquery".to_owned(),
                resource_kind: "model".to_owned(),
                resource_name: "orders".to_owned(),
                database: owned(Some("it's")),
                schema: None,
            }),
            expected_message: "bigquery execution requires explicit target schema. model 'orders' resolved to database=\"it's\" schema=None. Set them in the model config, the environment config, or the project defaults.",
        },
        MessageTestCase {
            description: "a loader collision",
            error: TargetError::LoaderCollision(LoaderCollision {
                left_target: "dev".to_owned(),
                right_target: "prod".to_owned(),
                database: None,
                schema: owned(Some("raw")),
            }),
            expected_message: "Managed loader write collision: targets 'dev' and 'prod' both resolve to database=None schema='raw'. Set distinct targets.dev.loader_schema and targets.prod.loader_schema values.",
        },
        MessageTestCase {
            description: "a managed write without a schema",
            error: TargetError::ManagedWriteSchema("Model 'orders'".to_owned()),
            expected_message: "Model 'orders' has no explicitly resolved physical write schema. Set schema on the resource or its defaults, the selected target or its loader_schema, or the project's only top-level [connection].",
        },
        MessageTestCase {
            description: "a model schema named like the connection's database file",
            error: TargetError::CatalogSchemaClash(CatalogSchemaClash {
                resource: "model 'orders'".to_owned(),
                schema: "shop".to_owned(),
                catalog: Catalog {
                    name: "Shop".to_owned(),
                    origin: CatalogOrigin::File,
                },
                writer: None,
            }),
            expected_message: "The model 'orders' uses schema 'shop', which has the name of the DuckDB database 'Shop' (case is ignored), so DuckDB cannot tell whether 'shop.<name>' means the schema or the database. Rename the schema, or rename the database file so its name up to the first dot differs.",
        },
        MessageTestCase {
            description: "a source schema named like an attached database, which a seed writes",
            error: TargetError::CatalogSchemaClash(CatalogSchemaClash {
                resource: "source 'raw_orders'".to_owned(),
                schema: "raw".to_owned(),
                catalog: Catalog {
                    name: "raw".to_owned(),
                    origin: CatalogOrigin::Attached,
                },
                writer: Some("seed 'order_codes'".to_owned()),
            }),
            expected_message: "The source 'raw_orders' reads schema 'raw', which seed 'order_codes' writes and which has the name of the DuckDB database 'raw' (case is ignored), so DuckDB cannot tell whether 'raw.<name>' means the schema or the database. Rename the schema, or set a different alias on the attached database. Or set database on the source to the database that holds it.",
        },
        MessageTestCase {
            description: "a seed schema named like a MotherDuck database",
            error: TargetError::CatalogSchemaClash(CatalogSchemaClash {
                resource: "seed 'products'".to_owned(),
                schema: "analytics".to_owned(),
                catalog: Catalog {
                    name: "analytics".to_owned(),
                    origin: CatalogOrigin::MotherDuck,
                },
                writer: None,
            }),
            expected_message: "The seed 'products' uses schema 'analytics', which has the name of the DuckDB database 'analytics' (case is ignored), so DuckDB cannot tell whether 'analytics.<name>' means the schema or the database. Rename the schema, or connect to a MotherDuck database with a different name.",
        },
        MessageTestCase {
            description: "a model schema named like a built-in database",
            error: TargetError::CatalogSchemaClash(CatalogSchemaClash {
                resource: "model 'events'".to_owned(),
                schema: "Temp".to_owned(),
                catalog: Catalog {
                    name: "temp".to_owned(),
                    origin: CatalogOrigin::Builtin,
                },
                writer: None,
            }),
            expected_message: "The model 'events' uses schema 'Temp', which has the name of the DuckDB database 'temp' (case is ignored), so DuckDB cannot tell whether 'Temp.<name>' means the schema or the database. DuckDB reserves this name, so rename the schema.",
        },
        MessageTestCase {
            description: "a model schema named like an in-memory database",
            error: TargetError::CatalogSchemaClash(CatalogSchemaClash {
                resource: "model 'events'".to_owned(),
                schema: "memory".to_owned(),
                catalog: Catalog {
                    name: "memory".to_owned(),
                    origin: CatalogOrigin::Memory,
                },
                writer: None,
            }),
            expected_message: "The model 'events' uses schema 'memory', which has the name of the DuckDB database 'memory' (case is ignored), so DuckDB cannot tell whether 'memory.<name>' means the schema or the database. DuckDB calls an in-memory database memory, so rename the schema.",
        },
        MessageTestCase {
            description: "a named target without a schema",
            error: TargetError::NamedTargetSchema("ci".to_owned()),
            expected_message: "Named target 'ci' must explicitly set schema to a nonblank literal or 'preserve'. Resource schemas, defaults, and connection schemas do not select a named target schema strategy.",
        },
        MessageTestCase {
            description: "an intermediate loader under a preserved target schema",
            error: TargetError::PreservedLoaderSchema("raw_orders".to_owned()),
            expected_message: "Intermediate loader 'raw_orders' would write to a schema named 'preserve'. The target's schema 'preserve' keeps each model's own schema, and a loader has none, so its destination must name a schema.",
        },
        MessageTestCase {
            description: "two resources on one relation of a named target",
            error: TargetError::DuplicateRelation(DuplicateRelation {
                target: owned(Some("prod")),
                relation: "analytics.orders".to_owned(),
                first: "model 'orders'".to_owned(),
                second: "seed 'order_seed'".to_owned(),
            }),
            expected_message: "Target 'prod' writes model 'orders' and seed 'order_seed' to the same relation 'analytics.orders', so one would overwrite the other. Set a different alias on one of them.",
        },
        MessageTestCase {
            description: "two resources on one relation without named targets",
            error: TargetError::DuplicateRelation(DuplicateRelation {
                target: None,
                relation: "main.orders".to_owned(),
                first: "model 'a'".to_owned(),
                second: "model 'b'".to_owned(),
            }),
            expected_message: "The project writes model 'a' and model 'b' to the same relation 'main.orders', so one would overwrite the other. Set a different alias on one of them.",
        },
        MessageTestCase {
            description: "two resources whose relations differ only in case on a named target",
            error: TargetError::CaseCollision(CaseCollision {
                target: owned(Some("prod")),
                first: WrittenRelation {
                    resource: "model 'orders'".to_owned(),
                    relation: "analytics.orders".to_owned(),
                },
                second: WrittenRelation {
                    resource: "model 'mixed_orders'".to_owned(),
                    relation: "analytics.\"Orders\"".to_owned(),
                },
            }),
            expected_message: "Target 'prod' writes model 'orders' to analytics.orders and model 'mixed_orders' to analytics.\"Orders\", names that differ only in case or quotes. SQLBuild matches a table to its model ignoring case and quotes, so one of them would rebuild on every run. Give one of them a different alias, or move it to another schema.",
        },
        MessageTestCase {
            description: "a Snowflake preserve target without a loader schema for its cost history",
            error: TargetError::UnplacedOwnTables {
                target: Some("prod".to_owned()),
                adapter: "snowflake".to_owned(),
                tables: "resource cost history",
                schema: Some("preserve".to_owned()),
            },
            expected_message: "Target 'prod' sets schema = 'preserve', so each model keeps its own schema, and the snowflake adapter has no default schema, so SQLBuild has no schema for its resource cost history. Add default_schema = \"...\" to [targets.prod] in sqlbuild_project.toml; SQLBuild keeps its own tables there.",
        },
        MessageTestCase {
            description: "a Snowflake target whose schema each model resolves",
            error: TargetError::UnplacedOwnTables {
                target: Some("prod".to_owned()),
                adapter: "snowflake".to_owned(),
                tables: "resource cost history",
                schema: Some("${CTX:model.domain}".to_owned()),
            },
            expected_message: "Target 'prod' sets schema = '${CTX:model.domain}', which each model resolves for itself, and the snowflake adapter has no default schema, so SQLBuild has no schema for its resource cost history. Add default_schema = \"...\" to [targets.prod] in sqlbuild_project.toml; SQLBuild keeps its own tables there.",
        },
        MessageTestCase {
            description: "a BigQuery target without a schema",
            error: TargetError::UnplacedOwnTables {
                target: Some("dev".to_owned()),
                adapter: "bigquery".to_owned(),
                tables: "query diff results",
                schema: None,
            },
            expected_message: "Target 'dev' sets no schema, and the bigquery adapter has no default schema, so SQLBuild has no schema for its query diff results. Add default_schema = \"...\" to [targets.dev] in sqlbuild_project.toml; SQLBuild keeps its own tables there.",
        },
        MessageTestCase {
            description: "a Snowflake project without a selected target",
            error: TargetError::UnplacedOwnTables {
                target: None,
                adapter: "snowflake".to_owned(),
                tables: "resource cost history",
                schema: None,
            },
            expected_message: "No target is selected, and the snowflake adapter has no default schema, so SQLBuild has no schema for its resource cost history. Run with --target, or set default_target in sqlbuild_project.toml, naming a target with a schema or default_schema; SQLBuild keeps its own tables there.",
        },
    ];

    for test_case in test_cases {
        let message = target_error_message(&test_case.error);

        assert_eq!(
            message, test_case.expected_message,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_schema_when_reading_explicit_write_schema_then_matches_python() {
    let test_cases = [
        SchemaTestCase {
            description: "a padded schema is stripped",
            schema: Some(" analytics\t"),
            expected_schema: Some("analytics"),
        },
        SchemaTestCase {
            description: "preserve is not a physical schema",
            schema: Some(" preserve "),
            expected_schema: None,
        },
        SchemaTestCase {
            description: "a blank schema is none",
            schema: Some("\u{3000}"),
            expected_schema: None,
        },
        SchemaTestCase {
            description: "no schema is none",
            schema: None,
            expected_schema: None,
        },
    ];

    for test_case in test_cases {
        let schema = explicit_write_schema(test_case.schema);

        assert_eq!(
            schema.as_deref(),
            test_case.expected_schema,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_shared_namespaces_when_choosing_first_then_sorts_by_python_repr() {
    let test_cases = [
        NamespaceTestCase {
            description: "a quoted string sorts before None",
            namespaces: &[(None, Some("raw")), (Some("db"), Some("raw"))],
            expected_namespace: Some((Some("db"), Some("raw"))),
        },
        NamespaceTestCase {
            description: "no namespace is shared",
            namespaces: &[],
            expected_namespace: None,
        },
    ];

    for test_case in test_cases {
        let namespaces: Vec<(Option<String>, Option<String>)> = test_case
            .namespaces
            .iter()
            .map(|(database, schema)| (owned(*database), owned(*schema)))
            .collect();

        let first = first_shared_namespace(&namespaces);

        assert_eq!(
            first,
            test_case
                .expected_namespace
                .map(|(database, schema)| (owned(database), owned(schema))),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_written_relations_when_finding_a_duplicate_then_names_the_first_pair_the_dialect_merges() {
    let test_cases = [
        DuplicateRelationTestCase {
            description: "distinct relations do not clash",
            dialect: Some("duckdb"),
            relations: &[("model 'a'", "dev.a"), ("model 'b'", "dev.b")],
            expected_clash: None,
        },
        DuplicateRelationTestCase {
            description: "the earlier writer comes first, past an unrelated relation",
            dialect: Some("duckdb"),
            relations: &[
                ("model 'a'", "dev.orders"),
                ("model 'b'", "dev.customers"),
                ("seed 'c'", "dev.orders"),
            ],
            expected_clash: Some(("model 'a'", "seed 'c'", false)),
        },
        DuplicateRelationTestCase {
            description: "DuckDB names that differ only in case are one relation",
            dialect: Some("duckdb"),
            relations: &[("model 'a'", "dev.Orders"), ("model 'b'", "DEV.orders")],
            expected_clash: Some(("model 'a'", "model 'b'", false)),
        },
        DuplicateRelationTestCase {
            description: "BigQuery names that differ only in case are two relations SQLBuild can't tell apart",
            dialect: Some("bigquery"),
            relations: &[("model 'a'", "p.ds.Orders"), ("model 'b'", "p.ds.orders")],
            expected_clash: Some(("model 'a'", "model 'b'", true)),
        },
        DuplicateRelationTestCase {
            description: "ClickHouse names that differ only in case are two relations SQLBuild can't tell apart",
            dialect: Some("clickhouse"),
            relations: &[("model 'a'", "dev.Orders"), ("model 'b'", "dev.orders")],
            expected_clash: Some(("model 'a'", "model 'b'", true)),
        },
        DuplicateRelationTestCase {
            description: "a case-sensitive dialect still finds an exact match behind a case variant",
            dialect: Some("clickhouse"),
            relations: &[
                ("model 'a'", "dev.Orders"),
                ("model 'b'", "dev.orders"),
                ("model 'c'", "dev.orders"),
            ],
            expected_clash: Some(("model 'b'", "model 'c'", false)),
        },
        DuplicateRelationTestCase {
            description: "a PostgreSQL bare name and a quoted name differing in case are two relations SQLBuild can't tell apart",
            dialect: Some("postgres"),
            relations: &[
                ("model 'orders'", "dev.orders"),
                ("model 'mixed_orders'", "dev.\"Orders\""),
            ],
            expected_clash: Some(("model 'orders'", "model 'mixed_orders'", true)),
        },
        DuplicateRelationTestCase {
            description: "an exact duplicate wins over an earlier case-only pair",
            dialect: Some("postgres"),
            relations: &[
                ("model 'a'", "dev.orders"),
                ("model 'b'", "dev.\"Orders\""),
                ("model 'c'", "dev.\"Orders\""),
            ],
            expected_clash: Some(("model 'b'", "model 'c'", false)),
        },
        DuplicateRelationTestCase {
            description: "PostgreSQL names in different schemas don't clash",
            dialect: Some("postgres"),
            relations: &[
                ("model 'a'", "dev.orders"),
                ("model 'b'", "prod.\"Orders\""),
            ],
            expected_clash: None,
        },
    ];

    for test_case in test_cases {
        let relations: Vec<WrittenRelation> = test_case
            .relations
            .iter()
            .map(|(resource, relation)| WrittenRelation {
                resource: (*resource).to_owned(),
                relation: (*relation).to_owned(),
            })
            .collect();

        let clash = first_duplicate_relation(test_case.dialect, &relations).map(|clash| {
            (
                clash.first.resource.as_str(),
                clash.second.resource.as_str(),
                clash.case_only,
            )
        });

        assert_eq!(clash, test_case.expected_clash, "{}", test_case.description);
    }
}

#[test]
fn given_duckdb_connection_when_naming_catalogs_then_matches_duckdb_names() {
    let test_cases = [
        CatalogNamesTestCase {
            description: "a database file is named up to its first dot, keeping its case",
            motherduck: false,
            database: Some("data/Shop.v2.DuckDB"),
            attached: &[],
            expected_names: &["Shop", "system", "temp"],
        },
        CatalogNamesTestCase {
            description: "leading dots of a file name are skipped",
            motherduck: false,
            database: Some("~/data/.shop.duckdb"),
            attached: &[],
            expected_names: &["shop", "system", "temp"],
        },
        CatalogNamesTestCase {
            description: "a file without an extension keeps its whole name",
            motherduck: false,
            database: Some("shop"),
            attached: &[],
            expected_names: &["shop", "system", "temp"],
        },
        CatalogNamesTestCase {
            description: "a named in-memory database is called memory",
            motherduck: false,
            database: Some(":memory:orders"),
            attached: &[],
            expected_names: &["memory", "system", "temp"],
        },
        CatalogNamesTestCase {
            description: "attached databases use their alias, else a DuckDB or SQLite file's first-dot name",
            motherduck: false,
            database: Some("shop.duckdb"),
            attached: &[
                (Some("Raw"), "lake/raw.duckdb", None),
                (None, "lake/archive.2025.duckdb", Some("DUCKDB")),
                (None, "legacy.v1.db", Some("sqlite")),
                (None, "dbname=crm host=localhost", Some("postgres")),
            ],
            expected_names: &["shop", "Raw", "archive", "legacy", "system", "temp"],
        },
        CatalogNamesTestCase {
            description: "a MotherDuck database drops its prefix and query",
            motherduck: true,
            database: Some("md:analytics?saas_mode=true"),
            attached: &[],
            expected_names: &["analytics", "system", "temp"],
        },
        CatalogNamesTestCase {
            description: "a MotherDuck connection without a database name has no known catalog",
            motherduck: true,
            database: Some("md:"),
            attached: &[],
            expected_names: &["system", "temp"],
        },
    ];

    for test_case in test_cases {
        let attached: Vec<AttachedDatabase> = test_case
            .attached
            .iter()
            .map(|(alias, path, kind)| AttachedDatabase {
                alias: owned(*alias),
                path: (*path).to_owned(),
                kind: owned(*kind),
            })
            .collect();

        let catalogs: Vec<Catalog> =
            duckdb_catalogs(test_case.motherduck, test_case.database, &attached);

        let names: Vec<&str> = catalogs
            .iter()
            .map(|catalog| catalog.name.as_str())
            .collect();
        assert_eq!(names, test_case.expected_names, "{}", test_case.description);
    }
}

#[test]
fn given_schema_when_finding_clashing_catalog_then_ignores_case() {
    let test_cases = [
        ClashingCatalogTestCase {
            description: "a schema with the file's first-dot name in another case clashes",
            database: "SHOP.v2.duckdb",
            schema: "shop",
            expected_catalog: Some(("SHOP", CatalogOrigin::File)),
        },
        ClashingCatalogTestCase {
            description: "a schema named like the whole file name does not clash",
            database: "shop.v2.duckdb",
            schema: "shop_v2",
            expected_catalog: None,
        },
        ClashingCatalogTestCase {
            description: "a built-in database name clashes in any case",
            database: "shop.duckdb",
            schema: "System",
            expected_catalog: Some(("system", CatalogOrigin::Builtin)),
        },
        ClashingCatalogTestCase {
            description: "memory does not clash on a connection to a database file",
            database: "shop.duckdb",
            schema: "memory",
            expected_catalog: None,
        },
        ClashingCatalogTestCase {
            description: "DuckDB's default schema does not clash",
            database: "shop.duckdb",
            schema: "main",
            expected_catalog: None,
        },
    ];

    for test_case in test_cases {
        let catalogs: Vec<Catalog> = duckdb_catalogs(false, Some(test_case.database), &[]);

        let catalog: Option<(&str, CatalogOrigin)> = clashing_catalog(test_case.schema, &catalogs)
            .map(|catalog| (catalog.name.as_str(), catalog.origin));

        assert_eq!(
            catalog, test_case.expected_catalog,
            "{}",
            test_case.description
        );
    }
}
