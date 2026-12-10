//! A reconcile works on one state table's mirrored rows in one physical namespace.

use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::models::Parameter;
use crate::warehouse_metadata::models::{WarehouseHistoryKind, WarehouseStateLocation};

/// The mirror table a reconcile of `kind` works on; catalog and statistics observations change with every read, so they have no record hashes.
pub(crate) fn reconciled_table(kind: WarehouseHistoryKind) -> Result<&'static str, ControlError> {
    if matches!(
        kind,
        WarehouseHistoryKind::Catalog | WarehouseHistoryKind::Statistics
    ) {
        return Err(ControlError::Invalid(format!(
            "{} observations have no record hashes",
            kind.as_str()
        )));
    }
    Ok(kind.mirror_table())
}

/// The condition and its first parameters that select the location target's rows in `location`.
pub(crate) fn namespace(
    (location_id, target): (Uuid, &str),
    location: &WarehouseStateLocation,
) -> (String, Vec<Parameter>) {
    let mut parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Text(location.schema.clone()),
    ];
    let database = match &location.database {
        Some(database) => {
            parameters.push(Parameter::Text(database.clone()));
            "state_database=$4"
        }
        None => "state_database IS NULL",
    };
    (
        format!("location_id=$1 AND target=$2 AND state_schema=$3 AND {database}"),
        parameters,
    )
}
