use crate::source_connections::main::source_connections::source_connections;
use crate::source_connections::tests::helpers::read_templated;
use crate::source_connections::tests::test_types::{
    SourceConnectionsTestCase, TemplatedConnectionTestCase,
};

const LAKE: &str = "[lake]\nkind = \"databricks\"\nserver_hostname = \"dbc-1.cloud.databricks.com\"\n\
    client_id = \"reader\"\nclient_secret = \"secret\"\ncatalog = \"main\"\n";

#[test]
fn given_source_connection_settings_when_reading_them_then_sqlload_checks_them_and_templates_stay_text()
 {
    let test_cases = [
        SourceConnectionsTestCase {
            description: "ODBC sources cannot run in SQLBuild",
            toml: "[shop]\nkind = 'odbc'\ndsn = 'inventory'\n",
            expected_result: Err(
                "SQLBuild does not support ODBC source connection 'shop'. Use a supported source kind.",
            ),
        },
        SourceConnectionsTestCase {
            description: "an http connection with a templated token and a rate limit",
            toml: "[shop]\nkind = \"http\"\nbase_url = \"https://shop.example\"\n\
                   auth = { kind = \"bearer\" }\ntoken = \"${env:SHOP_TOKEN}\"\nrate_limit = \"10/s\"\n\
                   [files]\nkind = \"s3\"\nbucket = \"landing\"\n",
            expected_result: Ok(&[("files", "s3"), ("shop", "http")]),
        },
        SourceConnectionsTestCase {
            description: "an unknown setting gets SQLLoad's message",
            toml: "[shop]\nkind = \"http\"\nbase_url = \"https://shop.example\"\nrate_limt = \"10/s\"\n",
            expected_result: Err(
                "unknown field `rate_limt`, expected one of `base_url`, `auth`, `token`, `username`, \
                 `password`, `client_id`, `client_secret`, `refresh_token`, `headers`, \
                 `rate_limit`, `max_in_flight`, `retries`\nin `connections.shop`\n",
            ),
        },
        SourceConnectionsTestCase {
            description: "an unknown kind lists SQLLoad's kinds",
            toml: "[shop]\nkind = \"htp\"\n",
            expected_result: Err(
                "unknown variant `htp`, expected one of `snowflake`, `databricks`, `bigquery`, \
                 `clickhouse`, `postgres`, `s3`, `gcs`, `filesystem`, `sftp`, `duckdb`, \
                 `motherduck`, `odbc`, `google_sheets`, `http`\nin `connections.shop.kind`\n",
            ),
        },
        SourceConnectionsTestCase {
            description: "a template where SQLLoad wants a number fails as the text the user wrote",
            toml: "[erp]\nkind = \"postgres\"\nhost = \"db\"\nuser = \"reader\"\ndbname = \"erp\"\n\
                   keepalives_count = \"${env:ERP_KEEPALIVES}\"\n",
            expected_result: Err(
                "invalid type: string \"${env:ERP_KEEPALIVES}\", expected u32\nin `connections.erp`\n",
            ),
        },
    ];
    for test_case in test_cases {
        let table: toml::Table = toml::from_str(test_case.toml).expect("test TOML");
        let read: Result<Vec<(String, &str)>, String> =
            source_connections(table, &[]).map(|connections| {
                connections
                    .iter()
                    .map(|(name, connection)| (name.clone(), connection.kind()))
                    .collect()
            });
        assert_eq!(
            read.as_ref()
                .map(|pairs| pairs
                    .iter()
                    .map(|(name, kind)| (name.as_str(), *kind))
                    .collect::<Vec<_>>())
                .map_err(String::as_str),
            test_case.expected_result.map(<[(&str, &str)]>::to_vec),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_templated_settings_when_reading_them_then_unknown_values_wait_for_connect_time_and_known_ones_name_their_template()
 {
    let test_cases = [
        TemplatedConnectionTestCase {
            description: "a volume whose variable is unset is left to connect time",
            toml: "http_path = \"/sql/1.0/warehouses/abc123\"\nvolume = \"${ENV:LAKE_VOLUME}\"\n",
            templated: &[("volume", "${ENV:LAKE_VOLUME}", false)],
            expected_result: Ok(&[]),
        },
        TemplatedConnectionTestCase {
            description: "a volume read from a set variable is checked and names it",
            toml: "http_path = \"/sql/1.0/warehouses/abc123\"\nvolume = \"landing\"\n",
            templated: &[("volume", "${ENV:LAKE_VOLUME}", true)],
            expected_result: Err(
                "invalid project:\n  - [connections.lake] volume \"landing\" must be CATALOG.SCHEMA.VOLUME, \
                 an existing Unity Catalog volume (read from ${ENV:LAKE_VOLUME})",
            ),
        },
        TemplatedConnectionTestCase {
            description: "a literal setting beside an unknown one is still checked",
            toml: "http_path = \"/warehouses\"\nvolume = \"${ENV:LAKE_VOLUME}\"\n",
            templated: &[("volume", "${ENV:LAKE_VOLUME}", false)],
            expected_result: Err(
                "invalid project:\n  - [connections.lake] http_path \"/warehouses\" is not a SQL warehouse's; \
                 SQLLoad runs statements on a SQL warehouse, such as /sql/1.0/warehouses/abc123",
            ),
        },
        TemplatedConnectionTestCase {
            description: "known valid values read as the connection",
            toml: "http_path = \"/sql/1.0/warehouses/abc123\"\nvolume = \"main.landing.files\"\n",
            templated: &[("volume", "${ENV:LAKE_VOLUME}", true)],
            expected_result: Ok(&["lake"]),
        },
    ];
    for test_case in test_cases {
        let text: String = format!("{LAKE}{}", test_case.toml);
        assert_eq!(
            read_templated(&text, test_case.templated)
                .as_ref()
                .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>())
                .map_err(String::as_str),
            test_case.expected_result.map(<[&str]>::to_vec),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_unknown_template_when_sqlload_refuses_the_connection_then_only_problems_quoting_it_wait()
 {
    let test_cases = [
        TemplatedConnectionTestCase {
            description: "a setting that two settings must pair with keeps its pairing problem",
            toml: "[lake]\nkind = \"s3\"\nbucket = \"landing\"\naccess_key_id = \"${ENV:LAKE_KEY}\"\n",
            templated: &[("access_key_id", "${ENV:LAKE_KEY}", false)],
            expected_result: Err(
                "invalid project:\n  - [connections.lake] access_key_id and secret_access_key go together: set \
                 both to sign in with them, or neither to use the environment's keys, a profile or the instance role",
            ),
        },
        TemplatedConnectionTestCase {
            description: "a nested template SQLLoad names by its inner key waits",
            toml: "[lake]\nkind = \"http\"\nbase_url = \"https://shop.example\"\n\
                   client_id = \"reader\"\nclient_secret = \"secret\"\n\
                   auth = { kind = \"oauth2_client_credentials\", token_url = \"${ENV:TOKEN_URL}\" }\n",
            templated: &[("auth", "${ENV:TOKEN_URL}", false)],
            expected_result: Ok(&[]),
        },
        TemplatedConnectionTestCase {
            description: "a setting holding two templates waits on either",
            toml: "[lake]\nkind = \"http\"\nbase_url = \"https://shop.example\"\n\
                   client_id = \"reader\"\nclient_secret = \"secret\"\n\
                   auth = { kind = \"oauth2_client_credentials\", scope = \"${ENV:SCOPE}\", \
                   token_url = \"${ENV:TOKEN_URL}\" }\n",
            templated: &[
                ("auth", "${ENV:SCOPE}", false),
                ("auth", "${ENV:TOKEN_URL}", false),
            ],
            expected_result: Ok(&[]),
        },
        TemplatedConnectionTestCase {
            description: "a renamed key is refused even when its value is unknown",
            toml: "[lake]\nkind = \"databricks\"\nserver_hostname = \"dbc-1.cloud.databricks.com\"\n\
                   client_id = \"reader\"\nclient_secret = \"secret\"\ncatalog = \"main\"\n\
                   warehouse_id = \"${ENV:WAREHOUSE_ID}\"\n",
            templated: &[("warehouse_id", "${ENV:WAREHOUSE_ID}", false)],
            expected_result: Err(
                "invalid project:\n  - [connections.lake]: warehouse_id was renamed http_path; write http_path = ...",
            ),
        },
        TemplatedConnectionTestCase {
            description: "an ODBC connection is refused whatever its templates",
            toml: "[lake]\nkind = \"odbc\"\ndsn = \"${ENV:LAKE_DSN}\"\n",
            templated: &[("dsn", "${ENV:LAKE_DSN}", false)],
            expected_result: Err(
                "SQLBuild does not support ODBC source connection 'lake'. Use a supported source kind.",
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            read_templated(test_case.toml, test_case.templated)
                .as_ref()
                .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>())
                .map_err(String::as_str),
            test_case.expected_result.map(<[&str]>::to_vec),
            "{}",
            test_case.description
        );
    }
}
