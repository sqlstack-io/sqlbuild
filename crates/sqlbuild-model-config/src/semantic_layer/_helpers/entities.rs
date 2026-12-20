//! The entities a model inherits from its keys and snapshot settings, named without guessing.

use crate::errors::ConfigError;
use crate::header_metadata::models::{DeclaredKeys, ForeignKey};
use crate::semantic_layer::_helpers::block::EntityName;
use crate::semantic_layer::_helpers::text::Site;
use crate::semantic_layer::models::{EntityKind, SemanticEntity};

/// A snapshot's unique key columns and its valid-from and valid-to columns.
pub(crate) type NaturalKey = (Vec<String>, (String, String));

/// The model's own entity, one per foreign key, and checks that every name is set and unique.
pub(crate) fn inherited_entities(
    (model, keys): (&str, &DeclaredKeys),
    natural: Option<NaturalKey>,
    names: &[EntityName],
    site: Site<'_>,
) -> Result<Vec<SemanticEntity>, ConfigError> {
    let own: Option<SemanticEntity> = match natural {
        Some((columns, validity)) => Some(SemanticEntity {
            name: short_name(model),
            kind: EntityKind::Natural,
            columns,
            target: None,
            validity: Some(validity),
        }),
        None => (!keys.primary.is_empty()).then(|| SemanticEntity {
            name: short_name(model),
            kind: EntityKind::Primary,
            columns: keys.primary.clone(),
            target: None,
            validity: None,
        }),
    };
    check_names(keys, names, site)?;
    let foreign: Vec<SemanticEntity> = keys
        .foreign
        .iter()
        .map(|key| foreign_entity(key, keys, names, site))
        .collect::<Result<_, ConfigError>>()?;
    let entities: Vec<SemanticEntity> = own.into_iter().chain(foreign).collect();
    match entities
        .iter()
        .enumerate()
        .find(|(index, entity)| is_named_before(&entities[..*index], &entity.name))
    {
        Some((_, entity)) => Err(site
            .error(&format!("has two entities named '{}'", entity.name))
            .with_help("name one of them in semantic (entities (<role> (column <name>)))")),
        None => Ok(entities),
    }
}

/// Refuse an `entities` name for columns that are no foreign key, and two names for one foreign key.
fn check_names(
    keys: &DeclaredKeys,
    names: &[EntityName],
    site: Site<'_>,
) -> Result<(), ConfigError> {
    if let Some((name, columns)) = names
        .iter()
        .find(|(_, columns)| !is_foreign_key(keys, columns))
    {
        return Err(site
            .error(&format!(
                "entity '{name}' names {}, which no foreign key declares",
                quoted(columns)
            ))
            .with_help(
                "entities only name foreign keys declared with references or keys (foreign [...])",
            ));
    }
    for (index, (name, columns)) in names.iter().enumerate() {
        if let Some(first) = named_earlier(&names[..index], columns) {
            return Err(site
                .error(&format!(
                    "entities '{first}' and '{name}' name the same foreign key"
                ))
                .with_help("give each foreign key one name"));
        }
    }
    Ok(())
}

/// The first of `earlier` that names `columns`, if any.
fn named_earlier<'names>(earlier: &'names [EntityName], columns: &[String]) -> Option<&'names str> {
    earlier
        .iter()
        .find(|(_, named)| same_columns(named, columns))
        .map(|(name, _)| name.as_str())
}

/// Whether two column lists name the same columns in order, ignoring ASCII case as declared keys do.
fn same_columns(left: &[String], right: &[String]) -> bool {
    lowered(left) == lowered(right)
}

/// Column names in ASCII lower case.
fn lowered(columns: &[String]) -> Vec<String> {
    columns
        .iter()
        .map(|column| column.to_ascii_lowercase())
        .collect()
}

/// How `entities` names `columns`: `column x` for one, `columns [a, b]` for several.
fn column_setting(columns: &[String]) -> String {
    match columns {
        [column] => format!("column {column}"),
        _ => format!("columns [{}]", columns.join(", ")),
    }
}

/// One foreign key's entity, named in `entities` or after its target when it is the only key to it.
fn foreign_entity(
    key: &ForeignKey,
    keys: &DeclaredKeys,
    names: &[EntityName],
    site: Site<'_>,
) -> Result<SemanticEntity, ConfigError> {
    let named: Option<&String> = names
        .iter()
        .find(|(_, columns)| same_columns(columns, &key.columns))
        .map(|(name, _)| name);
    let siblings: Vec<&ForeignKey> = keys
        .foreign
        .iter()
        .filter(|other| other.to == key.to)
        .collect();
    let name: String = match named {
        Some(name) => name.clone(),
        None if siblings.len() == 1 => short_name(&target_name(&key.to)),
        None => {
            let columns: Vec<String> = siblings
                .iter()
                .map(|other| other.columns.join("+"))
                .collect();
            let roles: Vec<String> = siblings
                .iter()
                .map(|other| format!("<role> ({})", column_setting(&other.columns)))
                .collect();
            return Err(site
                .error(&format!(
                    "has {} foreign keys to {} ({}), so each needs an entity name",
                    siblings.len(),
                    key.to,
                    quoted(&columns)
                ))
                .with_help(format!(
                    "name them in semantic (entities ({}))",
                    roles.join(", ")
                )));
        }
    };
    Ok(SemanticEntity {
        name,
        kind: EntityKind::Foreign,
        columns: key.columns.clone(),
        target: Some((key.to.clone(), key.fields.clone())),
        validity: None,
    })
}

/// Whether `columns` are exactly one declared foreign key's columns.
fn is_foreign_key(keys: &DeclaredKeys, columns: &[String]) -> bool {
    keys.foreign
        .iter()
        .any(|key| same_columns(&key.columns, columns))
}

/// Whether one of `earlier` is named `name`.
fn is_named_before(earlier: &[SemanticEntity], name: &str) -> bool {
    earlier.iter().any(|other| other.name == name)
}

/// The last quoted argument of a target call, such as `customers` in `__ref("customers")`.
fn target_name(call: &str) -> String {
    call.rsplit('"').nth(1).unwrap_or(call).to_owned()
}

/// A name's last dotted part, such as `dim_users` in `marts.dim_users`.
fn short_name(name: &str) -> String {
    name.rsplit('.').next().unwrap_or(name).to_owned()
}

/// Column names quoted and joined for a message.
fn quoted(columns: &[String]) -> String {
    columns
        .iter()
        .map(|column| format!("'{column}'"))
        .collect::<Vec<String>>()
        .join(", ")
}
