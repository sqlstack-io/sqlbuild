use crate::yaml_entries::_helpers::freshness::freshness_minutes;
use crate::yaml_entries::tests::helpers::{
    dlt_group, loaded_sources, loads_outcome, map, sources, sources_outcome, text,
    unknown_source_key,
};
use crate::yaml_entries::tests::test_types::{
    FreshnessDurationTestCase, Node, SourcesDocumentTestCase, lines, parse_error,
};

#[test]
fn given_sources_documents_when_parsing_then_matches_python_sources_and_errors() {
    let test_cases = [
        SourcesDocumentTestCase {
            description: "a dlt_sources group is an unknown key",
            document: dlt_group(vec![
                ("type", text("sql_database")),
                (
                    "resources",
                    Node::List(vec![map(vec![("name", text("orders"))])]),
                ),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml sources file has unknown keys: dlt_sources; allowed keys: load, load_defaults, loads, sources",
            ),
        },
        SourcesDocumentTestCase {
            description: "an ingestr block on a source is an unknown key",
            document: sources(vec![
                ("name", text("orders")),
                (
                    "ingestr",
                    map(vec![("source_table", text("public.orders"))]),
                ),
            ]),
            expected_sources: parse_error(&unknown_source_key("ingestr")),
        },
        SourcesDocumentTestCase {
            description: "final reads a table through its deduplicating form",
            document: sources(vec![
                ("name", text("customers")),
                ("schema", text("raw")),
                ("final", Node::Bool(true)),
            ]),
            expected_sources: lines(&["customers loader=- managed=false schema=raw table=- final"]),
        },
        SourcesDocumentTestCase {
            description: "final false is a plain read",
            document: sources(vec![
                ("name", text("customers")),
                ("final", Node::Bool(false)),
            ]),
            expected_sources: lines(&["customers loader=- managed=false schema=- table=-"]),
        },
        SourcesDocumentTestCase {
            description: "final on an expression source",
            document: sources(vec![
                ("name", text("customers")),
                ("expression", text("SELECT 1 AS id")),
                ("final", Node::Bool(true)),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'customers' cannot define final with expression",
            ),
        },
        SourcesDocumentTestCase {
            description: "a loading setting on a source a loader fills",
            document: sources(vec![
                ("name", text("orders")),
                ("managed", Node::Bool(true)),
                ("write_strategy", text("merge")),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'orders' is filled by @loader 'orders', so it \
                 can't set write_strategy; set write_strategy= on @loader, which takes SQLLoad's \
                 table options",
            ),
        },
        SourcesDocumentTestCase {
            description: "a write strategy on an unmanaged source",
            document: sources(vec![
                ("name", text("orders")),
                ("write_strategy", text("append")),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'orders' can't set write_strategy; a source that \
                 isn't loaded has no loading settings, and the @loader or load that fills one sets \
                 them",
            ),
        },
        SourcesDocumentTestCase {
            description: "the retired loader key is an unknown key",
            document: sources(vec![
                ("name", text("orders")),
                ("loader", text("load_orders")),
            ]),
            expected_sources: parse_error(&unknown_source_key("loader")),
        },
        SourcesDocumentTestCase {
            description: "freshness type without column or query",
            document: sources(vec![
                ("name", text("orders")),
                ("freshness", map(vec![("type", text("timestamp"))])),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml source freshness type and filter require column or query",
            ),
        },
        SourcesDocumentTestCase {
            description: "a load fills the sources named after it, and no others",
            document: loaded_sources(
                vec![
                    ("name", text("shop")),
                    ("kind", text("postgres")),
                    ("connection", text("shop_db")),
                ],
                vec![
                    vec![
                        ("name", text("shop__orders")),
                        ("description", text("Orders")),
                    ],
                    vec![("name", text("shopping__carts"))],
                    vec![("name", text("shop__"))],
                ],
            ),
            expected_sources: lines(&[
                "load shop",
                "shop__orders loader=- managed=false schema=- table=- load=shop",
                "shopping__carts loader=- managed=false schema=- table=-",
                "shop__ loader=- managed=false schema=- table=-",
            ]),
        },
        SourcesDocumentTestCase {
            description: "a load fills a source by its physical table: a renamed table, or table:",
            document: loaded_sources(
                vec![
                    ("name", text("shop")),
                    (
                        "tables",
                        map(vec![(
                            "public.entry_state",
                            map(vec![("name", text("Entry_State"))]),
                        )]),
                    ),
                ],
                vec![
                    vec![("name", text("entry_state"))],
                    vec![("name", text("orders")), ("table", text("shop__orders"))],
                    vec![("name", text("carts")), ("table", text("shop_carts"))],
                    vec![
                        ("name", text("partners")),
                        ("schema", text("raw")),
                        ("table", text("partner_list")),
                    ],
                ],
            ),
            expected_sources: lines(&[
                "load shop",
                "entry_state loader=- managed=false schema=- table=- load=shop",
                "orders loader=- managed=false schema=- table=shop__orders load=shop",
                "carts loader=- managed=false schema=- table=shop_carts load=shop",
                "partners loader=- managed=false schema=raw table=partner_list",
            ]),
        },
        SourcesDocumentTestCase {
            description: "a files load fills the source its literal table_name names, in any case",
            document: loaded_sources(
                vec![
                    ("name", text("lake")),
                    ("kind", text("files")),
                    ("table_name", text("Lake_Orders")),
                ],
                vec![
                    vec![("name", text("lake_orders"))],
                    vec![("name", text("lake_customers"))],
                ],
            ),
            expected_sources: lines(&[
                "load lake",
                "lake_orders loader=- managed=false schema=- table=- load=lake",
                "lake_customers loader=- managed=false schema=- table=-",
            ]),
        },
        SourcesDocumentTestCase {
            description: "a files load's table_name template fills only the sources named after the load",
            document: loaded_sources(
                vec![
                    ("name", text("lake")),
                    ("kind", text("files")),
                    ("table_name", text("{stem}")),
                ],
                vec![
                    vec![("name", text("stem"))],
                    vec![("name", text("lake__orders"))],
                ],
            ),
            expected_sources: lines(&[
                "load lake",
                "stem loader=- managed=false schema=- table=-",
                "lake__orders loader=- managed=false schema=- table=- load=lake",
            ]),
        },
        SourcesDocumentTestCase {
            description: "only a files load's table_name names its one table",
            document: loaded_sources(
                vec![
                    ("name", text("shop")),
                    ("kind", text("postgres")),
                    ("table_name", text("orders")),
                ],
                vec![vec![("name", text("orders"))]],
            ),
            expected_sources: lines(&[
                "load shop",
                "orders loader=- managed=false schema=- table=-",
            ]),
        },
        SourcesDocumentTestCase {
            description: "the source a files load's table_name fills takes its schema from the load",
            document: loaded_sources(
                vec![
                    ("name", text("lake")),
                    ("kind", text("files")),
                    ("table_name", text("orders")),
                ],
                vec![vec![("name", text("orders")), ("schema", text("raw"))]],
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'orders' is filled by the load 'lake', \
                 so it can't set schema; the load writes into its own destination_schema, or the \
                 target's loader_schema",
            ),
        },
        SourcesDocumentTestCase {
            description: "a source a load fills can't set what the load decides",
            document: loaded_sources(
                vec![("name", text("shop"))],
                vec![vec![
                    ("name", text("shop__orders")),
                    ("write_strategy", text("merge")),
                ]],
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'shop__orders' is filled by the load 'shop', \
                 so it can't set write_strategy; set it in the load, with SQLLoad's keys, under \
                 `load` or `load.tables`",
            ),
        },
        SourcesDocumentTestCase {
            description: "a source a load fills takes its schema from the load",
            document: loaded_sources(
                vec![("name", text("shop"))],
                vec![vec![
                    ("name", text("shop__orders")),
                    ("schema", text("raw")),
                ]],
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'shop__orders' is filled by the load 'shop', \
                 so it can't set schema; the load writes into its own destination_schema, or the \
                 target's loader_schema",
            ),
        },
        SourcesDocumentTestCase {
            description: "a load needs a name",
            document: loaded_sources(vec![("kind", text("postgres"))], Vec::new()),
            expected_sources: parse_error(
                "/project/sources/shop.yml load must define non-empty string 'name'",
            ),
        },
        SourcesDocumentTestCase {
            description: "a load is a mapping",
            document: map(vec![("load", text("shop"))]),
            expected_sources: parse_error(
                "/project/sources/shop.yml load must be a mapping of SQLLoad source settings \
                 with a name",
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            sources_outcome(&test_case.document),
            test_case.expected_sources,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_sources_files_with_several_loads_when_parsing_then_each_load_takes_its_file_defaults_and_fills_its_own_sources()
 {
    let defaults = || {
        map(vec![
            ("kind", text("files")),
            ("connection", text("lake")),
            ("format", text("parquet")),
            ("destination_schema", text("raw")),
        ])
    };
    let document = |loads: Vec<Node>, defaults: Option<Node>, entries: Vec<Vec<(&str, Node)>>| {
        let mut file: Vec<(&str, Node)> = vec![("loads", Node::List(loads))];
        file.extend(defaults.map(|defaults| ("load_defaults", defaults)));
        file.push((
            "sources",
            Node::List(entries.into_iter().map(map).collect()),
        ));
        map(file)
    };
    let orders = || {
        map(vec![
            ("name", text("orders")),
            ("path", text("shop/orders/")),
            ("table_name", text("orders")),
        ])
    };
    let support = || {
        map(vec![
            ("name", text("support")),
            ("kind", text("postgres")),
            ("connection", text("support_db")),
            ("format", Node::Null),
        ])
    };
    let test_cases = [
        SourcesDocumentTestCase {
            description: "each load keeps its own settings, then takes the defaults it doesn't set; a null drops one",
            document: document(
                vec![orders(), support()],
                Some(defaults()),
                vec![
                    vec![("name", text("orders")), ("description", text("Orders"))],
                    vec![("name", text("support__tickets"))],
                ],
            ),
            expected_sources: lines(&[
                "load orders path=shop/orders/ table_name=orders kind=files connection=lake \
                 format=parquet destination_schema=raw",
                "load support kind=postgres connection=support_db destination_schema=raw",
                "orders loader=- managed=false schema=raw table=- load=orders",
                "support__tickets loader=- managed=false schema=raw table=- load=support",
            ]),
        },
        SourcesDocumentTestCase {
            description: "a null with no default to drop stays as authored",
            document: document(
                vec![map(vec![("name", text("shop")), ("format", Node::Null)])],
                None,
                vec![vec![("name", text("shop__orders"))]],
            ),
            expected_sources: lines(&[
                "load shop format=None",
                "shop__orders loader=- managed=false schema=- table=- load=shop",
            ]),
        },
        SourcesDocumentTestCase {
            description: "a file can't declare both load and loads",
            document: map(vec![
                ("load", map(vec![("name", text("shop"))])),
                ("loads", Node::List(vec![orders()])),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml declares both load and loads; list every load of the \
                 file under loads",
            ),
        },
        SourcesDocumentTestCase {
            description: "load_defaults applies only to loads",
            document: map(vec![
                ("load", map(vec![("name", text("shop"))])),
                ("load_defaults", defaults()),
            ]),
            expected_sources: parse_error(
                "/project/sources/shop.yml load_defaults applies to the entries of loads; list \
                 the file's loads under loads, or set the settings in load",
            ),
        },
        SourcesDocumentTestCase {
            description: "load_defaults without loads",
            document: map(vec![("load_defaults", defaults())]),
            expected_sources: parse_error(
                "/project/sources/shop.yml load_defaults applies to the entries of loads, and the \
                 file has none",
            ),
        },
        SourcesDocumentTestCase {
            description: "load_defaults can't set a table name every load must set itself",
            document: document(
                vec![orders()],
                Some(map(vec![("table_name", text("orders"))])),
                Vec::new(),
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml load_defaults can't set table_name; each load sets its \
                 own",
            ),
        },
        SourcesDocumentTestCase {
            description: "load_defaults is a mapping",
            document: document(vec![orders()], Some(text("files")), Vec::new()),
            expected_sources: parse_error(
                "/project/sources/shop.yml load_defaults must be a mapping of the SQLLoad source \
                 settings the file's loads share",
            ),
        },
        SourcesDocumentTestCase {
            description: "loads is a list",
            document: map(vec![("loads", orders())]),
            expected_sources: parse_error(
                "/project/sources/shop.yml loads must be a list of loads, each a mapping of \
                 SQLLoad source settings with a name",
            ),
        },
        SourcesDocumentTestCase {
            description: "each listed load needs a name, and its message counts from one",
            document: document(
                vec![orders(), map(vec![("kind", text("postgres"))])],
                None,
                Vec::new(),
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml loads entry 2 must define non-empty string 'name'",
            ),
        },
        SourcesDocumentTestCase {
            description: "a shared depends_on is each load's own, and checked as its own",
            document: document(
                vec![orders()],
                Some(map(vec![(
                    "depends_on",
                    Node::List(vec![text("export_orders")]),
                )])),
                Vec::new(),
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml load 'orders': depends_on entry export_orders isn't \
                 `kind:name`; kinds are model, source, seed, load, asset, loader, job, tag",
            ),
        },
        SourcesDocumentTestCase {
            description: "a source in a loads file needs a load that fills it",
            document: document(
                vec![orders()],
                Some(defaults()),
                vec![vec![("name", text("partners")), ("schema", text("crm"))]],
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'partners' is filled by no load in the file; \
                 name it {load}__partners after the load that fills it or name it under that \
                 load's tables, or move an external source to a sources file without loads",
            ),
        },
        SourcesDocumentTestCase {
            description: "table: alone points at no load when the file has a loads list",
            document: document(
                vec![orders()],
                Some(defaults()),
                vec![vec![("name", text("tickets")), ("table", text("tickets"))]],
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'tickets' reads the table 'tickets', which no \
                 load in the file names; name the table {load}__tickets after the load that \
                 fills it, or name it under that load's tables",
            ),
        },
        SourcesDocumentTestCase {
            description: "a source two loads name is refused, naming both",
            document: document(
                vec![
                    orders(),
                    map(vec![
                        ("name", text("archive")),
                        ("table_name", text("Orders")),
                    ]),
                ],
                Some(defaults()),
                vec![vec![("name", text("orders"))]],
            ),
            expected_sources: parse_error(
                "/project/sources/shop.yml source 'orders' reads a table the loads 'orders' and \
                 'archive' each name; give each load's table its own name",
            ),
        },
        SourcesDocumentTestCase {
            description: "of loads whose names begin a source's, the longest fills it",
            document: document(
                vec![
                    map(vec![("name", text("shop"))]),
                    map(vec![("name", text("shop__eu"))]),
                ],
                None,
                vec![
                    vec![("name", text("shop__eu__orders"))],
                    vec![("name", text("shop__orders"))],
                ],
            ),
            expected_sources: lines(&[
                "load shop",
                "load shop__eu",
                "shop__eu__orders loader=- managed=false schema=- table=- load=shop__eu",
                "shop__orders loader=- managed=false schema=- table=- load=shop",
            ]),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            loads_outcome(&test_case.document),
            test_case.expected_sources,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_freshness_durations_when_measuring_then_matches_python_duration_rules() {
    let test_cases = [
        FreshnessDurationTestCase {
            description: "minutes",
            text: "15m",
            expected_minutes: Some(15),
        },
        FreshnessDurationTestCase {
            description: "hours",
            text: "2h",
            expected_minutes: Some(120),
        },
        FreshnessDurationTestCase {
            description: "days",
            text: "1d",
            expected_minutes: Some(1_440),
        },
        FreshnessDurationTestCase {
            description: "two units",
            text: "1d2h",
            expected_minutes: None,
        },
        FreshnessDurationTestCase {
            description: "seconds",
            text: "30s",
            expected_minutes: None,
        },
        FreshnessDurationTestCase {
            description: "zero",
            text: "0m",
            expected_minutes: None,
        },
        FreshnessDurationTestCase {
            description: "non-ASCII decimal digits",
            text: "\u{0661}\u{0665}m",
            expected_minutes: Some(15),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            freshness_minutes(test_case.text),
            test_case.expected_minutes,
            "{}",
            test_case.description
        );
    }
}
