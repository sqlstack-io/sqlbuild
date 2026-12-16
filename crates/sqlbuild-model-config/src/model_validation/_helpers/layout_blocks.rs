//! The table layout blocks of a MODEL header, one per warehouse, each checked by its own rules.

use sqlbuild_core::text::main::is_word_char::is_word_char;

use crate::model_validation::_helpers::config::{
    ConfigView, model_header_help, non_blank_string_check, one_of, sorted_values, text_if_string,
};
use crate::model_validation::constants::{
    BIGQUERY_BOOLEAN_OPTION, BIGQUERY_LAYOUT_BLOCK, BIGQUERY_LAYOUT_FIELDS,
    BIGQUERY_MAX_CLUSTER_COLUMNS, BIGQUERY_OPTIONS, BIGQUERY_PARTITION_FUNCTIONS,
    CLICKHOUSE_LAYOUT_BLOCK, CLICKHOUSE_LAYOUT_FIELDS, CLUSTER_BY_KEY, DATABRICKS_LAYOUT_BLOCK,
    DATABRICKS_LAYOUT_FIELDS, DELTA_COLUMN_MAPPING_PROPERTY, DELTA_PROPERTY_PREFIX,
    DELTA_TABLE_PROPERTIES, ENGINE_FAMILY_SUFFIX, ENGINE_KEY, INDEX_KEY, LAYOUT_BLOCK_KEYS,
    OPTIONS_KEY, ORDER_BY_KEY, OWNED_LAYOUT_SETTINGS, PARTITION_BY_KEY,
    PHYSICAL_STORAGE_MATERIALIZATIONS, PRIMARY_KEY_KEY, SNOWFLAKE_LAYOUT_BLOCK,
    SNOWFLAKE_LAYOUT_FIELDS, SNOWFLAKE_OPTIONS, SQLSERVER_INDEX_KINDS, SQLSERVER_LAYOUT_BLOCK,
    SQLSERVER_LAYOUT_FIELDS, TABLE_BACKED_MATERIALIZATIONS, TABLE_PROPERTIES_KEY,
    TABLE_SETTINGS_KEY, UNSUPPORTED_ENGINE_PREFIXES,
};
use crate::model_validation::models::ValidationStop;
use crate::model_validation::types::Check;
use crate::types::{AuthoredNode, NodeKind};

/// One warehouse's layout block: its fields, read like a config, and errors naming the block.
struct LayoutBlock<'a, 'v, N> {
    name: &'static str,
    fields: ConfigView<'a, N>,
    model: &'v ConfigView<'a, N>,
}

impl<'a, N: AuthoredNode> LayoutBlock<'a, '_, N> {
    /// `model '<name>': <block>.<field> <text>`.
    fn error(&self, field: &str, text: impl std::fmt::Display) -> ValidationStop {
        self.model.error(format!("{}.{field} {text}", self.name))
    }

    fn get(&self, field: &str) -> Option<&N> {
        self.fields.get(field)
    }
}

/// Check every layout block a model sets, whichever adapter its targets use.
pub(crate) fn check_layout_blocks<N: AuthoredNode>(config: &ConfigView<'_, N>) -> Check {
    if config.first_present(&LAYOUT_BLOCK_KEYS).is_none() {
        return Ok(());
    }
    let materialized: Option<String> = config.string("materialized")?;
    for name in LAYOUT_BLOCK_KEYS {
        let Some(value) = config.get(name) else {
            continue;
        };
        let (materializations, kinds): (&[&str], &str) = if name == SQLSERVER_LAYOUT_BLOCK {
            (
                &TABLE_BACKED_MATERIALIZATIONS,
                "table, incremental and snapshot",
            )
        } else {
            (&PHYSICAL_STORAGE_MATERIALIZATIONS, "table and incremental")
        };
        if !materialized
            .as_deref()
            .is_some_and(|value| one_of(value, materializations))
        {
            return Err(config.error(format!("{name} (...) is only valid for {kinds} models")));
        }
        let block = layout_block(config, name, value)?;
        match name {
            CLICKHOUSE_LAYOUT_BLOCK => check_clickhouse(&block)?,
            BIGQUERY_LAYOUT_BLOCK => check_bigquery(&block)?,
            SNOWFLAKE_LAYOUT_BLOCK => check_snowflake(&block)?,
            DATABRICKS_LAYOUT_BLOCK => check_databricks(&block)?,
            SQLSERVER_LAYOUT_BLOCK => check_sqlserver(&block)?,
            _ => {}
        }
    }
    Ok(())
}

/// The block's fields, refusing a value that is not a block or a field the warehouse lacks.
fn layout_block<'a, 'v, N: AuthoredNode>(
    config: &'v ConfigView<'a, N>,
    name: &'static str,
    value: &N,
) -> Result<LayoutBlock<'a, 'v, N>, ValidationStop> {
    let allowed: &[&str] = match name {
        CLICKHOUSE_LAYOUT_BLOCK => &CLICKHOUSE_LAYOUT_FIELDS,
        BIGQUERY_LAYOUT_BLOCK => &BIGQUERY_LAYOUT_FIELDS,
        SNOWFLAKE_LAYOUT_BLOCK => &SNOWFLAKE_LAYOUT_FIELDS,
        SQLSERVER_LAYOUT_BLOCK => &SQLSERVER_LAYOUT_FIELDS,
        _ => &DATABRICKS_LAYOUT_FIELDS,
    };
    if value.kind() != NodeKind::Map {
        return Err(config.error(format!(
            "{name} must be a block of layout fields, like {name} ({} ...)",
            allowed[0]
        )));
    }
    let entries: Vec<(N, N)> = value.entries();
    for (key, _) in &entries {
        let field: Option<String> = text_if_string(key);
        if !field.as_deref().is_some_and(|field| one_of(field, allowed)) {
            return Err(config.error(format!(
                "{name} has no layout field '{}'; its fields are: {}",
                key.python_str(),
                sorted_values(allowed)
            )));
        }
    }
    Ok(LayoutBlock {
        name,
        fields: ConfigView::new(entries, config.model_name),
        model: config,
    })
}

fn check_clickhouse<N: AuthoredNode>(block: &LayoutBlock<'_, '_, N>) -> Check {
    check_engine(block)?;
    let order_by: Option<Vec<String>> = expressions(block, ORDER_BY_KEY)?;
    if let Some(value) = block.get(PARTITION_BY_KEY)
        && !non_blank_string_check(value)
    {
        return Err(block.error(
            PARTITION_BY_KEY,
            "must be a non-empty SQL expression string",
        ));
    }
    check_primary_key(block, order_by.as_deref())?;
    check_settings(
        block,
        TABLE_SETTINGS_KEY,
        |name| identifier_like(name, false),
        "must map setting names to strings, integers or booleans",
    )
}

fn check_engine<N: AuthoredNode>(block: &LayoutBlock<'_, '_, N>) -> Check {
    let Some(value) = block.get(ENGINE_KEY) else {
        return Ok(());
    };
    let engine: Option<String> = text_if_string(value).map(|text| text.trim().to_owned());
    let name: Option<&str> = engine
        .as_deref()
        .and_then(call_name)
        .filter(|name| name.ends_with(ENGINE_FAMILY_SUFFIX));
    match name {
        Some(name)
            if !UNSUPPORTED_ENGINE_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix)) =>
        {
            Ok(())
        }
        _ => Err(ValidationStop::Error(
            block
                .model
                .config_error(format!(
                    "{}.{ENGINE_KEY} '{}' must be a non-replicated MergeTree-family table engine",
                    block.name,
                    value.python_str()
                ))
                .with_help(model_header_help(
                    "to name a MergeTree-family engine",
                    "clickhouse (engine 'ReplacingMergeTree(updated_at)')",
                )),
        )),
    }
}

/// The name before a call's parenthesized arguments, or the whole text when it has none.
fn call_name(text: &str) -> Option<&str> {
    let (name, rest) = match text.find('(') {
        Some(open) => (&text[..open], &text[open..]),
        None => (text, ""),
    };
    let named: bool = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    let arguments: bool = rest.is_empty() || (rest.ends_with(')') && balanced(rest));
    (named && arguments).then_some(name)
}

/// The expressions of a string or a list of strings, failing for anything else.
fn expressions<N: AuthoredNode>(
    block: &LayoutBlock<'_, '_, N>,
    field: &str,
) -> Result<Option<Vec<String>>, ValidationStop> {
    let Some(value) = block.get(field) else {
        return Ok(None);
    };
    let items: Vec<N> = match value.kind() {
        NodeKind::Str => vec![value.clone()],
        NodeKind::List | NodeKind::Tuple => value.items(),
        _ => Vec::new(),
    };
    let texts: Vec<String> = items
        .iter()
        .filter(|item| non_blank_string_check(*item))
        .filter_map(text_if_string)
        .map(|text| text.trim().to_owned())
        .collect();
    if texts.is_empty() || texts.len() != items.len() {
        return Err(block.error(field, "must be a SQL expression string or a list of them"));
    }
    Ok(Some(texts))
}

/// Column names, written plainly or in backticks, failing for expressions and other values.
fn columns<N: AuthoredNode>(
    block: &LayoutBlock<'_, '_, N>,
    field: &str,
) -> Result<Option<Vec<String>>, ValidationStop> {
    let Some(texts) = expressions(block, field)? else {
        return Ok(None);
    };
    if let Some(expression) = texts.iter().find(|text| !column_name(text)) {
        return Err(block.error(
            field,
            format!("takes column names, not expressions like '{expression}'"),
        ));
    }
    Ok(Some(texts))
}

fn column_name(text: &str) -> bool {
    match text
        .strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
    {
        Some(quoted) => !quoted.is_empty() && !quoted.contains('`'),
        None => !text.is_empty() && text.chars().all(is_word_char),
    }
}

fn check_primary_key<N: AuthoredNode>(
    block: &LayoutBlock<'_, '_, N>,
    order_by: Option<&[String]>,
) -> Check {
    let Some(primary_key) = expressions(block, PRIMARY_KEY_KEY)? else {
        return Ok(());
    };
    let primary_key: Vec<String> = key_elements(&primary_key);
    let prefix: bool =
        order_by.is_some_and(|order_by| key_elements(order_by).starts_with(&primary_key));
    if prefix {
        return Ok(());
    }
    Err(block.error(
        PRIMARY_KEY_KEY,
        format!("must be a prefix of {}.{ORDER_BY_KEY}", block.name),
    ))
}

/// The key's element expressions: each text unwrapped and split at its top-level commas.
fn key_elements(texts: &[String]) -> Vec<String> {
    texts
        .iter()
        .flat_map(|text| top_level_items(unwrapped(text.trim())))
        .collect()
}

/// `text` without one pair of parentheses enclosing all of it.
fn unwrapped(text: &str) -> &str {
    let inner: Option<&str> = text
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'));
    match inner {
        Some(inner) if balanced(inner) => inner,
        _ => text,
    }
}

/// Whether every bracket in `text` outside quotes closes within it.
fn balanced(text: &str) -> bool {
    let mut depth: i64 = 0;
    let mut quote: Option<char> = None;
    for character in text.chars() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"' | '`') => quote = Some(character),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            (None, _) => {}
        }
    }
    depth == 0 && quote.is_none()
}

/// `text` split at commas outside quotes and brackets, each item trimmed.
fn top_level_items(text: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let mut current: String = String::new();
    let mut depth: i64 = 0;
    let mut quote: Option<char> = None;
    for character in text.chars() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"' | '`') => quote = Some(character),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                items.push(current.trim().to_owned());
                current.clear();
                continue;
            }
            (None, _) => {}
        }
        current.push(character);
    }
    items.push(current.trim().to_owned());
    items
}

/// Check a block of named settings whose values are strings, integers or booleans.
fn check_settings<N: AuthoredNode>(
    block: &LayoutBlock<'_, '_, N>,
    field: &str,
    named: impl Fn(&str) -> bool,
    shape: &str,
) -> Check {
    let Some(value) = block.get(field) else {
        return Ok(());
    };
    let valid: bool = value.kind() == NodeKind::Map
        && value.entries().iter().all(|(key, setting)| {
            key.with_text(&named).unwrap_or(false)
                && matches!(
                    setting.kind(),
                    NodeKind::Str | NodeKind::Bool(_) | NodeKind::Int { .. }
                )
        });
    if valid {
        return Ok(());
    }
    Err(block.error(field, shape))
}

/// A name of word characters starting with a letter or `_`, with `.` between parts when dotted.
fn identifier_like(name: &str, dotted: bool) -> bool {
    !name.is_empty() && (dotted || !name.contains('.')) && name.split('.').all(identifier_part)
}

/// One part of a name: word characters starting with a letter or `_`.
fn identifier_part(part: &str) -> bool {
    part.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && part.chars().all(is_name_char)
}

fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

fn check_bigquery<N: AuthoredNode>(block: &LayoutBlock<'_, '_, N>) -> Check {
    if let Some(value) = block.get(PARTITION_BY_KEY)
        && !text_if_string(value).is_some_and(|text| bigquery_partition(text.trim()))
    {
        return Err(block.error(
            PARTITION_BY_KEY,
            format!(
                "must be a column or a call to one of {}, like 'DATE(created_at)'",
                sorted_values(&BIGQUERY_PARTITION_FUNCTIONS)
            ),
        ));
    }
    if let Some(cluster_by) = columns(block, CLUSTER_BY_KEY)?
        && cluster_by.len() > BIGQUERY_MAX_CLUSTER_COLUMNS
    {
        return Err(block.error(
            CLUSTER_BY_KEY,
            format!("takes at most {BIGQUERY_MAX_CLUSTER_COLUMNS} columns"),
        ));
    }
    for (option, value) in options(block, &BIGQUERY_OPTIONS)? {
        if !block.fields.present(PARTITION_BY_KEY) {
            return Err(block.error(
                &format!("{OPTIONS_KEY}.{option}"),
                format!("needs {}.{PARTITION_BY_KEY}", block.name),
            ));
        }
        let valid: bool = if option == BIGQUERY_BOOLEAN_OPTION {
            matches!(value.kind(), NodeKind::Bool(false))
        } else {
            value.integer().is_some_and(|days| days > 0)
        };
        if !valid {
            let shape: &str = if option == BIGQUERY_BOOLEAN_OPTION {
                "must be false: SQLBuild's merges and checks read the table without a partition filter"
            } else {
                "must be a positive whole number of days"
            };
            return Err(block.error(&format!("{OPTIONS_KEY}.{option}"), shape));
        }
    }
    Ok(())
}

/// A BigQuery partition: a column, or one of the partitioning functions applied to arguments.
fn bigquery_partition(text: &str) -> bool {
    if column_name(text) {
        return true;
    }
    call_name(text).is_some_and(|name| {
        text.len() > name.len() && one_of(&name.to_ascii_uppercase(), &BIGQUERY_PARTITION_FUNCTIONS)
    })
}

/// The block's options, each name lower case, refusing one another key owns or the block lacks.
fn options<N: AuthoredNode>(
    block: &LayoutBlock<'_, '_, N>,
    allowed: &[&str],
) -> Result<Vec<(String, N)>, ValidationStop> {
    let Some(value) = block.get(OPTIONS_KEY) else {
        return Ok(Vec::new());
    };
    if value.kind() != NodeKind::Map {
        return Err(block.error(
            OPTIONS_KEY,
            format!(
                "must be a block of options, like options ({} ...)",
                allowed[0]
            ),
        ));
    }
    let mut read: Vec<(String, N)> = Vec::new();
    for (key, option) in value.entries() {
        let name: String = key.python_str().to_ascii_lowercase();
        owned_setting(block, &format!("{OPTIONS_KEY}.{name}"), &name)?;
        if !one_of(&name, allowed) {
            return Err(block.error(
                OPTIONS_KEY,
                format!(
                    "has no option '{}'; its options are: {}",
                    key.python_str(),
                    sorted_values(allowed)
                ),
            ));
        }
        read.push((name, option));
    }
    Ok(read)
}

/// Refuse a setting that another model key owns, naming that key.
fn owned_setting<N: AuthoredNode>(
    block: &LayoutBlock<'_, '_, N>,
    field: &str,
    name: &str,
) -> Check {
    let owner = OWNED_LAYOUT_SETTINGS
        .iter()
        .find(|owned| owned.setting.eq_ignore_ascii_case(name));
    match owner {
        Some(owned) => Err(ValidationStop::Error(
            block
                .model
                .config_error(format!(
                    "{}.{field} is set by {}, not the layout block",
                    block.name, owned.owner
                ))
                .with_help(model_header_help(owned.purpose, owned.example)),
        )),
        None => Ok(()),
    }
}

fn check_snowflake<N: AuthoredNode>(block: &LayoutBlock<'_, '_, N>) -> Check {
    let _ = expressions(block, CLUSTER_BY_KEY)?;
    for (option, value) in options(block, &SNOWFLAKE_OPTIONS)? {
        if !value.integer().is_some_and(|days| days >= 0) {
            return Err(block.error(
                &format!("{OPTIONS_KEY}.{option}"),
                "must be a whole number of days",
            ));
        }
    }
    Ok(())
}

/// `index` names a table index kind, or lists the columns of a clustered rowstore index.
fn check_sqlserver<N: AuthoredNode>(block: &LayoutBlock<'_, '_, N>) -> Check {
    let Some(value) = block.get(INDEX_KEY) else {
        return Ok(());
    };
    if value.kind() != NodeKind::Str {
        let _ = columns(block, INDEX_KEY)?;
        return Ok(());
    }
    if text_if_string(value).is_some_and(|kind| one_of(&kind, &SQLSERVER_INDEX_KINDS)) {
        return Ok(());
    }
    Err(block.error(
        INDEX_KEY,
        "must be 'clustered_columnstore', 'heap', or a list of columns for a clustered index, \
         like [order_id]",
    ))
}

fn check_databricks<N: AuthoredNode>(block: &LayoutBlock<'_, '_, N>) -> Check {
    let clustered: bool = columns(block, CLUSTER_BY_KEY)?.is_some();
    let partitioned: bool = columns(block, PARTITION_BY_KEY)?.is_some();
    if clustered && partitioned {
        return Err(block.error(
            CLUSTER_BY_KEY,
            format!(
                "and {}.{PARTITION_BY_KEY} cannot both be set: liquid clustering replaces \
                 partitioning",
                block.name
            ),
        ));
    }
    let Some(properties) = block.get(TABLE_PROPERTIES_KEY) else {
        return Ok(());
    };
    check_settings(
        block,
        TABLE_PROPERTIES_KEY,
        |name| identifier_like(name, true),
        "must map property names to strings, integers or booleans",
    )?;
    for (key, _) in properties.entries() {
        let name: String = key.python_str();
        let field: String = format!("{TABLE_PROPERTIES_KEY}.{name}");
        owned_setting(block, &field, &name)?;
        if name.eq_ignore_ascii_case(DELTA_COLUMN_MAPPING_PROPERTY) {
            return Err(block.error(
                &field,
                "is set by SQLBuild when a migration renames columns",
            ));
        }
        let delta: bool = name
            .get(..DELTA_PROPERTY_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(DELTA_PROPERTY_PREFIX));
        let known: bool = DELTA_TABLE_PROPERTIES
            .iter()
            .any(|property| property.eq_ignore_ascii_case(&name));
        if delta && !known {
            return Err(block.error(
                &field,
                format!(
                    "is not a Delta table property; the ones a layout block sets are: {}",
                    sorted_values(&DELTA_TABLE_PROPERTIES)
                ),
            ));
        }
    }
    Ok(())
}
