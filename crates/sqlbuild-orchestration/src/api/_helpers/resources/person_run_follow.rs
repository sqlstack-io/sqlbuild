//! A run's page follows each of its runs with one read: events, statements and, when asked, output, each on from its own cursor.

use crate::api::models::{LostRunBlock, LostRunBlocks, RunFollowQuery, RunFollowRecord};
use crate::runs::models::SqlRunHost;
use crate::warehouse_history::main::runs::read_person_run_statements::read_person_run_statements;
use crate::warehouse_history::models::RunStatementRecord;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::{DefaultRole, StandaloneRunFollowQuery};
use dagnet_server::api::types::RunPageHost;
use dagnet_server::run_output::models::FollowedOutput;
use dagnet_store::store::models::ControlStore;
use std::sync::Arc;
use uuid::Uuid;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/follow", operation_id = "followPersonRun",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), RunFollowQuery),
    responses((status = 200, body = RunFollowRecord, description = "The run's events and statements since the cursors given, and its output when asked; each part is authorized and audited as its own read is"),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 404, description = "Run not found for a person who may view the whole target")),
    security(("session" = []), ("cliSession" = [])))]
fn _schema_follow_run() {}

impl RunPageHost for SqlRunHost {
    type Block = LostRunBlock;
    type Blocks = LostRunBlocks;
    type Query = RunFollowQuery;
    type Cursor = (i64, u32);
    type Section = Arc<Vec<RunStatementRecord>>;
    type Page = RunFollowRecord;

    fn cursors(query: RunFollowQuery) -> (StandaloneRunFollowQuery, Self::Cursor) {
        (
            StandaloneRunFollowQuery {
                events_after: query.events_after,
                events_limit: query.events_limit,
                event_types: query.event_types,
                output: query.output,
                output_from: query.output_from,
                output_limit: query.output_limit,
            },
            (
                query.statements_after.unwrap_or(0),
                query.statements_limit.unwrap_or(1000),
            ),
        )
    }

    async fn section(
        store: &ControlStore,
        person: (&AuditContext, Uuid),
        run: (Uuid, &str, Uuid),
        (page, role): (Self::Cursor, DefaultRole),
    ) -> Result<Option<Self::Section>, ApiError> {
        Ok(read_person_run_statements(store, person, (run, page), role).await?)
    }

    fn page(
        events: Vec<Self::Event>,
        statements: Self::Section,
        output: FollowedOutput,
    ) -> RunFollowRecord {
        RunFollowRecord {
            events,
            statements: Arc::unwrap_or_clone(statements),
            output,
        }
    }
}
