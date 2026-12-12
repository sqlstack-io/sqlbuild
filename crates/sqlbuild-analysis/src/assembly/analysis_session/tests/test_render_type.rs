use serde_json::Value;
use sqlbabel_syntax::{CallMode, Dialect};

use crate::assembly::analysis_session::_helpers::dict_walk::render_type;
use crate::assembly::analysis_session::constants::CAST_AST_KIND;
use crate::parse_guard::main::sqlbabel_parse_options::sqlbabel_parse_options;

/// Each cast target in `value`, in the order the tree holds them.
fn cast_targets(value: &Value, found: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            if let Some(to) = map.get(CAST_AST_KIND).and_then(|cast| cast.get("to")) {
                found.push(to.clone());
            }
            map.values().for_each(|child| cast_targets(child, found));
        }
        Value::Array(items) => items.iter().for_each(|child| cast_targets(child, found)),
        _ => {}
    }
}

#[test]
fn given_snowflake_casts_to_user_types_when_rendering_then_they_render_as_custom() {
    let sql: &str = "SELECT CAST(a AS \"MyType\") AS a, CAST(b AS my_type(5)) AS b, \
                     CAST(c AS VARCHAR(10)) AS c";
    let statements = sqlbabel_parse::parse_statements_with(
        sql,
        Dialect::Snowflake,
        &sqlbabel_parse_options(),
        CallMode::Faithful,
    )
    .expect("the casts parse");
    let tree: Value = serde_json::to_value(&statements[0]).expect("the tree serializes");
    let mut targets: Vec<Value> = Vec::new();
    cast_targets(&tree, &mut targets);
    let rendered: Vec<Option<String>> = targets.iter().map(|to| render_type(Some(to))).collect();
    // SQLBabel 0.58 tagged both user types `custom`, which renders as CUSTOM.
    assert_eq!(
        rendered,
        vec![
            Some("CUSTOM".to_owned()),
            Some("CUSTOM".to_owned()),
            Some("VARCHAR(10)".to_owned()),
        ],
        "cast targets {targets:?}"
    );
}
