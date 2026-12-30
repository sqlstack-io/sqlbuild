use crate::config_values::main::config_entry::config_entry;
use crate::config_values::models::ConfigNode;
use crate::model_config_build::main::build_model_config::build_model_config;
use crate::model_config_build::models::{BuiltModelConfig, ConfigBuildInputs, ModelHeader};
use crate::model_config_build::tests::test_types::{
    BuildOutcome, BuildTestCase, FixedHost, Node, StoredAliasOutcome,
};

/// A string node.
pub(super) fn text(value: &str) -> Node {
    ConfigNode::Str(value.to_owned())
}

/// A string-keyed entry.
pub(super) fn named(key: &str, value: Node) -> (Node, Node) {
    (text(key), value)
}

/// The values and reads of building `orders` from the case's header, or the error text.
pub(super) fn built(test_case: &BuildTestCase) -> BuildOutcome {
    built_config(&test_case.header, test_case.target_namespace.clone(), None)
        .map(|built| (built.values, built.reads))
}

/// `orders`' built alias on `adapter`, and whether it is still the header's own value.
pub(super) fn built_alias(adapter: Option<&str>, alias: &str) -> StoredAliasOutcome {
    let built = built_config(
        &[named("alias", text(alias))],
        None,
        adapter.map(str::to_owned),
    )
    .expect("an alias builds");
    (
        config_entry(&built.values, "alias").cloned(),
        built.own_header_keys.iter().any(|key| key == "alias"),
    )
}

/// Building `orders` from `header` over fixed defaults, variables and environment.
fn built_config(
    header: &[(Node, Node)],
    target_namespace: Option<(Node, Node)>,
    adapter: Option<String>,
) -> Result<BuiltModelConfig<u8>, crate::model_config_build::models::ConfigBuildHalt<u8, String>> {
    let inputs: ConfigBuildInputs<u8> = ConfigBuildInputs {
        defaults: vec![
            named("materialized", text("view")),
            named("tags", ConfigNode::List(vec![text("core")])),
        ],
        path_defaults: Vec::new(),
        variables: vec![
            named("region", text("north")),
            named("count", ConfigNode::Int(3)),
        ],
        run_id: text("run_1"),
        target_name: text("dev"),
        target_namespace,
        adapter,
        stored_alias: |adapter, alias| {
            (adapter == Some("bigquery"))
                .then(|| {
                    alias
                        .strip_prefix('`')?
                        .strip_suffix('`')
                        .map(str::to_owned)
                })
                .flatten()
        },
        quoted_alias: |_, _| None,
    };
    let host = FixedHost {
        environment: vec![("SCHEMA_SUFFIX", "eu"), ("LITERAL_SCHEMA", "a${b}$${c}")],
    };
    let header = ModelHeader {
        entries: header,
        facts: None,
    };
    build_model_config((&host, &inputs), header, None, "orders")
}
