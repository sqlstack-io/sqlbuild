use crate::source_connections::main::source_connections::source_connections;
use crate::source_connections::tests::test_types::SourceConnectionsTestCase;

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
            source_connections(table).map(|connections| {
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
