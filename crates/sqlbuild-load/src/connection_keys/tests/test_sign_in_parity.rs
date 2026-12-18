use crate::connection_keys::main::connection_key_problem::connection_key_problem;
use crate::connection_keys::tests::test_types::SignInParityTestCase;
use crate::source_connections::main::source_connections::source_connections;

/// Every sign-in the adapter docs list, per warehouse: each passes SQLBuild's target check, and SQLLoad either reads through it or refuses it by name.
///
/// The list is kept by hand: a sign-in added to the docs needs a case here. SQLLoad also reads libpq's `PG*` variables, so run it without `PGSERVICE` or `PGSSLROOTCERT` set.
#[test]
fn given_each_documented_sign_in_when_both_tools_check_it_then_sqlbuild_accepts_it_and_sqlload_accepts_it_or_names_why_not()
 {
    let test_cases = [
        SignInParityTestCase {
            description: "Snowflake password",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\npassword = \"p\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake password with Duo MFA",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\npassword = \"p\"\nauthenticator = \"username_password_mfa\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake key pair from a file",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\nprivate_key_file = \"key.p8\"\nprivate_key_file_pwd = \"k\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake key pair inline",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\nprivate_key = \"-----BEGIN PRIVATE KEY-----\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake programmatic access token",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\nauthenticator = \"programmatic_access_token\"\ntoken = \"t\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake OAuth token",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"oauth\"\ntoken = \"t\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake OAuth client credentials",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"oauth_client_credentials\"\noauth_client_id = \"c\"\noauth_client_secret = \"s\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake OAuth authorization code",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"oauth_authorization_code\"\noauth_client_id = \"c\"\noauth_client_secret = \"s\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake browser single sign-on, which SQLLoad can't do yet",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\nauthenticator = \"externalbrowser\"\n",
            expected_refusal: Some(
                "authenticator \"externalbrowser\" is not one SQLLoad signs in with yet",
            ),
        },
        SignInParityTestCase {
            description: "Snowflake native Okta, which SQLLoad can't do yet",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\npassword = \"p\"\nauthenticator = \"https://acme.okta.com\"\n",
            expected_refusal: Some(
                "authenticator \"https://acme.okta.com\" is not one SQLLoad signs in with yet",
            ),
        },
        SignInParityTestCase {
            description: "Snowflake workload identity on AWS",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"workload_identity\"\nworkload_identity_provider = \"AWS\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake workload identity on GCP",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"workload_identity\"\nworkload_identity_provider = \"GCP\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake workload identity on Azure",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"workload_identity\"\nworkload_identity_provider = \"AZURE\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake workload identity from an OIDC token",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nauthenticator = \"workload_identity\"\nworkload_identity_provider = \"OIDC\"\ntoken = \"t\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake password with an MFA passcode",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\npassword = \"p\"\nauthenticator = \"username_password_mfa\"\npasscode = \"123456\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Snowflake password with the MFA passcode appended to it",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\npassword = \"p123456\"\nauthenticator = \"username_password_mfa\"\npasscode_in_password = true\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Databricks personal access token",
            settings: "kind = \"databricks\"\nserver_hostname = \"acme.cloud.databricks.com\"\nhttp_path = \"/sql/1.0/warehouses/abc\"\ntoken = \"dapi\"\ncatalog = \"main\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Databricks OAuth machine-to-machine",
            settings: "kind = \"databricks\"\nserver_hostname = \"acme.cloud.databricks.com\"\nhttp_path = \"/sql/1.0/warehouses/abc\"\nclient_id = \"c\"\nclient_secret = \"s\"\ncatalog = \"main\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "BigQuery service account key inline",
            settings: "kind = \"bigquery\"\nproject = \"acme\"\nlocation = \"EU\"\nservice_account_key = \"{}\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "BigQuery impersonating a service account",
            settings: "kind = \"bigquery\"\nproject = \"acme\"\nlocation = \"EU\"\nimpersonate_service_account = \"loader@acme.iam.gserviceaccount.com\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "BigQuery application default credentials",
            settings: "kind = \"bigquery\"\nproject = \"acme\"\nlocation = \"EU\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "BigQuery service account key file",
            settings: "kind = \"bigquery\"\nproject = \"acme\"\ncredentials_path = \"key.json\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Postgres password",
            settings: "kind = \"postgres\"\nhost = \"db\"\nport = 5432\nuser = \"u\"\npassword = \"p\"\ndbname = \"shop\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Postgres password, then a role to act as",
            settings: "kind = \"postgres\"\nhost = \"db\"\nuser = \"u\"\npassword = \"p\"\nrole = \"loader\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Postgres password file, here this crate's manifest; SQLLoad skips a missing one, as libpq does",
            settings: "kind = \"postgres\"\nhost = \"db\"\nuser = \"u\"\npassfile = \"Cargo.toml\"\ndbname = \"shop\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "Postgres Kerberos, which SQLLoad can't do",
            settings: "kind = \"postgres\"\nhost = \"db\"\nuser = \"u\"\nkrbsrvname = \"postgres\"\n",
            expected_refusal: Some("krbsrvname is a postgres connection key SQLLoad can't use yet"),
        },
        SignInParityTestCase {
            description: "ClickHouse user and password",
            settings: "kind = \"clickhouse\"\nhost = \"ch\"\nport = 8443\nsecure = true\nuser = \"u\"\npassword = \"p\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "ClickHouse URL with the user and password in it",
            settings: "kind = \"clickhouse\"\ndsn = \"clickhouse://u:p@ch:8443/default\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "MotherDuck access token",
            settings: "kind = \"motherduck\"\ndatabase = \"shop\"\ntoken = \"t\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "ClickHouse username and password",
            settings: "kind = \"clickhouse\"\nhost = \"ch\"\nusername = \"u\"\npassword = \"p\"\n",
            expected_refusal: None,
        },
        SignInParityTestCase {
            description: "MotherDuck token from the environment, so the connection sets none",
            settings: "kind = \"motherduck\"\ndatabase = \"shop\"\n",
            expected_refusal: None,
        },
    ];
    let mut mismatches: Vec<String> = Vec::new();
    for case in test_cases {
        let settings: toml::Table = toml::from_str(case.settings).expect("test settings are TOML");
        let kind: &str = settings["kind"].as_str().expect("each case names its kind");
        let keys: Vec<&str> = settings.keys().map(String::as_str).collect();
        if let Some(problem) = connection_key_problem(kind, &keys) {
            mismatches.push(format!(
                "{}: SQLBuild refuses it: {problem}",
                case.description
            ));
        }
        let mut connections = toml::Table::new();
        connections.insert("warehouse".to_owned(), toml::Value::Table(settings.clone()));
        let refusal: Option<String> = source_connections(connections).err();
        let expected: bool = match (case.expected_refusal, refusal.as_deref()) {
            (None, None) => true,
            (Some(expected), Some(refusal)) => refusal.contains(expected),
            _ => false,
        };
        if !expected {
            mismatches.push(format!(
                "{}: SQLLoad's verdict was {refusal:?}",
                case.description
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
