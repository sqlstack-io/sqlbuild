use crate::connection_keys::main::sqlload_connection::sqlload_connection;
use crate::connection_keys::tests::test_types::SqlloadConnectionTestCase;

#[test]
fn given_a_target_connection_when_handing_it_to_sqlload_then_sqlbuild_keys_are_dropped_and_keys_sqlload_cant_use_are_refused_by_name()
 {
    let test_cases = [
        SqlloadConnectionTestCase {
            description: "SQLBuild's own keys stay behind, so SQLLoad reads the rest",
            settings: "kind = \"snowflake\"\naccount = \"acme\"\nuser = \"u\"\ntoken = \"t\"\nauthenticator = \"programmatic_access_token\"\nsecondary_roles = [\"ALL\"]\n",
            expected: "snowflake",
        },
        SqlloadConnectionTestCase {
            description: "a Postgres key SQLLoad can't use yet is refused, naming it",
            settings: "kind = \"postgres\"\nhost = \"db\"\nuser = \"u\"\nkrbsrvname = \"postgres\"\n",
            expected: "krbsrvname is a postgres connection key SQLLoad can't use yet",
        },
    ];
    for case in test_cases {
        let settings: toml::Table = toml::from_str(case.settings).expect("test settings are TOML");
        let outcome: String = sqlload_connection("warehouse", settings)
            .map(|config| config.kind().to_owned())
            .unwrap_or_else(|message| message);
        assert!(
            outcome.contains(case.expected),
            "{}: {outcome}",
            case.description
        );
    }
}
