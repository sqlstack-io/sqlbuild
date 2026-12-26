//! The message Python raises for a target namespace check failure.

use dagnet_core::text::main::python_str_repr::python_str_repr;

use crate::assembly::target_checks::constants::PRESERVE_TARGET_VALUE;
use crate::assembly::target_checks::errors::TargetError;
use crate::assembly::target_checks::main::missing_target_parts::missing_target_parts;
use crate::assembly::target_checks::models::{CatalogOrigin, CatalogSchemaClash};

/// Python's `repr` of an optional string.
fn optional_repr(value: Option<&String>) -> String {
    value.map_or_else(|| "None".to_owned(), |text| python_str_repr(text))
}

/// The message of a DuckDB schema that has the name of a database, with its fixes.
fn catalog_schema_clash_message(clash: &CatalogSchemaClash) -> String {
    let catalog: &str = &clash.catalog.name;
    let fix: &str = match clash.catalog.origin {
        CatalogOrigin::File => {
            "Rename the schema, or rename the database file so its name up to the first dot differs."
        }
        CatalogOrigin::MotherDuck => {
            "Rename the schema, or connect to a MotherDuck database with a different name."
        }
        CatalogOrigin::Attached => {
            "Rename the schema, or set a different alias on the attached database."
        }
        CatalogOrigin::Memory => "DuckDB calls an in-memory database memory, so rename the schema.",
        CatalogOrigin::Builtin => "DuckDB reserves this name, so rename the schema.",
    };
    let (usage, source_fix): (String, &str) = match &clash.writer {
        Some(writer) => (
            format!("reads schema '{}', which {writer} writes and", clash.schema),
            " Or set database on the source to the database that holds it.",
        ),
        None => (format!("uses schema '{}',", clash.schema), ""),
    };
    format!(
        "The {} {usage} which has the name of the DuckDB database '{catalog}' (case is ignored), \
         so DuckDB cannot tell whether '{}.<name>' means the schema or the database. \
         {fix}{source_fix}",
        clash.resource, clash.schema,
    )
}

/// The `PlannerInputError` message of `error`.
pub fn target_error_message(error: &TargetError) -> String {
    match error {
        TargetError::MissingParts(parts) => format!(
            "{} execution requires explicit target {}. {} '{}' resolved to database={} schema={}. \
             Set them in the model config, the environment config, or the project defaults.",
            parts.adapter_name,
            missing_target_parts(parts.database.as_deref(), parts.schema.as_deref()).join(", "),
            parts.resource_kind,
            parts.resource_name,
            optional_repr(parts.database.as_ref()),
            optional_repr(parts.schema.as_ref()),
        ),
        TargetError::LoaderCollision(collision) => format!(
            "Managed loader write collision: targets '{left}' and '{right}' both resolve to \
             database={} schema={}. Set distinct targets.{left}.loader_schema and \
             targets.{right}.loader_schema values.",
            optional_repr(collision.database.as_ref()),
            optional_repr(collision.schema.as_ref()),
            left = collision.left_target,
            right = collision.right_target,
        ),
        TargetError::ManagedWriteSchema(label) => format!(
            "{label} has no explicitly resolved physical write schema. Set schema on the \
             resource or its defaults, the selected target or its loader_schema, or the \
             project's only top-level [connection]."
        ),
        TargetError::NamedTargetSchema(target) => format!(
            "Named target '{target}' must explicitly set schema to a nonblank literal or \
             '{PRESERVE_TARGET_VALUE}'. Resource schemas, defaults, and connection schemas do \
             not select a named target schema strategy."
        ),
        TargetError::PreservedLoaderSchema(loader) => format!(
            "Intermediate loader '{loader}' would write to a schema named \
             '{PRESERVE_TARGET_VALUE}'. The target's schema '{PRESERVE_TARGET_VALUE}' keeps each \
             model's own schema, and a loader has none, so its destination must name a schema."
        ),
        TargetError::PreservedNodeResults(target) => format!(
            "Target '{target}' keeps each model's own schema, so it has no schema for the \
             results of assets and checks. Set targets.{target}.default_schema; SQLBuild \
             keeps their results and its own tables there."
        ),
        TargetError::PreservedLoaderResults(target) => format!(
            "Target '{target}' keeps each model's own schema, so it has no schema for the \
             results of loaders. Set targets.{target}.loader_schema; loaders keep their results \
             there."
        ),
        TargetError::UnplacedOwnTables {
            target: None,
            adapter,
            tables,
            ..
        } => format!(
            "No target is selected, and the {adapter} adapter has no default schema, so SQLBuild \
             has no schema for its {tables}. Run with --target, or set default_target in \
             sqlbuild_project.toml, naming a target with a schema or default_schema; SQLBuild \
             keeps its own tables there."
        ),
        TargetError::UnplacedOwnTables {
            target: Some(target),
            adapter,
            tables,
            schema,
        } => format!(
            "Target '{target}' {}, and the {adapter} adapter has no default schema, so SQLBuild \
             has no schema for its {tables}. Add default_schema = \"...\" to [targets.{target}] in \
             sqlbuild_project.toml; SQLBuild keeps its own tables there.",
            match schema.as_deref() {
                Some(PRESERVE_TARGET_VALUE) => format!(
                    "sets schema = '{PRESERVE_TARGET_VALUE}', so each model keeps its own schema"
                ),
                Some(schema) if !schema.is_empty() =>
                    format!("sets schema = '{schema}', which each model resolves for itself"),
                _ => "sets no schema".to_owned(),
            }
        ),
        TargetError::DuplicateRelation(duplicate) => format!(
            "{} writes {} and {} to the same relation '{}', so one would overwrite the other. \
             Set a different alias on one of them.",
            duplicate.target.as_ref().map_or_else(
                || "The project".to_owned(),
                |target| format!("Target '{target}'")
            ),
            duplicate.first,
            duplicate.second,
            duplicate.relation,
        ),
        TargetError::CaseCollision(collision) => format!(
            "{} writes {} to {} and {} to {}, names that differ only in case or quotes. \
             SQLBuild matches a table to its model ignoring case and quotes, so one of them \
             would rebuild on every run. Give one of them a different alias, or move it to \
             another schema.",
            collision.target.as_ref().map_or_else(
                || "The project".to_owned(),
                |target| format!("Target '{target}'")
            ),
            collision.first.resource,
            collision.first.relation,
            collision.second.resource,
            collision.second.relation,
        ),
        TargetError::CatalogSchemaClash(clash) => catalog_schema_clash_message(clash),
    }
}
