//! A person evaluates a selection, reads the values its selectors take and the past runs they name, against the current publication.

use crate::runs::models::{PastRunsRead, SelectionVocabulary};
use dagnet_server::runs::models::{SelectionEvaluation, SelectionVariables};
use uuid::Uuid;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/selection",
    operation_id = "evaluateSelection",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("select" = Option<String>, Query, description = "Space-separated selectors, as `sqb build -s` takes them; empty selects every node"),
        ("exclude" = Option<String>, Query, description = "Space-separated selectors, as `--exclude` takes them"),
        ("offset" = Option<u32>, Query, description = "Sorted keys to skip"),
        ("limit" = Option<u32>, Query, description = "Page size; defaults to 1,000, clamped to 1..10,000")),
    responses((status = 200, body = SelectionEvaluation, description = "The selected keys, or why `sqb` refuses the selectors"),
        (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
fn _schema_evaluate() {}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/selection/vocabulary",
    operation_id = "readSelectionVocabulary",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = SelectionVocabulary),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
fn _schema_vocabulary() {}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/selection/variables",
    operation_id = "readSelectionVariables",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = SelectionVariables, description = "The project's variables on the target, with values for a reader who holds view.sql"),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
fn _schema_variables() {}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/selection/runs",
    operation_id = "readPastRuns",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("ids" = Option<String>, Query, description = "Comma-separated run IDs, each full or a unique prefix of at least 8 characters")),
    responses((status = 200, body = PastRunsRead, description = "What each run selected, didn't finish and skipped, or why one can't be read"),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
fn _schema_past_runs() {}
