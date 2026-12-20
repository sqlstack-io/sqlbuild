//! A selection's estimated query cost over a period, job by node, with daily series by job and top-level folder.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::runs::types::CommandPlanner;
use crate::warehouse_history::_helpers::cost_selection::selection_costs_in_days;
use crate::warehouse_history::_helpers::cost_summary::summarise;
use crate::warehouse_history::models::CostSelectionRecord;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The cost of the nodes `select` and `exclude` pick over the last `days` whole UTC days and the days before.
pub async fn read_person_cost_selection(
    store: &ControlStore,
    (planner, credentials): (&dyn CommandPlanner, (&AuditContext, Uuid)),
    (location_id, target): (Uuid, &str),
    ((select, exclude), days, default_role): ((&str, &str), u32, DefaultRole),
) -> Result<CostSelectionRecord, ControlError> {
    let (period, costs) = selection_costs_in_days(
        store,
        (planner, credentials),
        (location_id, target),
        ((select, exclude), days, default_role),
    )
    .await?;
    Ok(summarise(&period, costs))
}
