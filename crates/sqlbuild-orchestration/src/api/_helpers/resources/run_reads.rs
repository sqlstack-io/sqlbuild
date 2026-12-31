//! Location credentials can observe only their own runs; they cannot request or mutate work.

use crate::runs::models::SqlRunHost;
use dagnet_server::api::main::machine::require_location::require_location;
use dagnet_server::api::main::machine::require_resource::require_resource;
use dagnet_server::api::models::ReadResource;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::_helpers::resources::unreadable_runs::logged_unreadable_runs;
use crate::api::models::{
    RecallDeliveriesQuery, RecallDeliveryPageQuery, RecallDeliveryRunsQuery, RunRecallPath,
    RunRecallQuery, ServerFacts,
};
use crate::run_output::models::{RecallDeliveryCursor, RecallDeliveryPage};
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::listings::recall_delivery_page::recall_delivery_page as read_recall_delivery_page;
use crate::runs::models::{RunListing, RunNodeRecord};
use crate::store_recall::main::list_recall_invocations::list_recall_invocations;
use crate::store_recall::main::read_recall_view::read_recall_view;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::api::models::ReadQuery;
use dagnet_server::evidence::main::run_invocations::run_invocations;
use dagnet_server::runs::constants::RECALL_DELIVERY_RUNS_PER_PAGE;
use dagnet_server::runs::main::lifecycle::list_run_nodes::list_run_nodes;
use dagnet_server::runs::main::recall_delivery::recall_deliveries::recall_deliveries as list_recall_deliveries;
use dagnet_server::runs::models::{
    RecallDeliveryInvocation, RecallDeliveryRunCursor, RecallDeliveryRunsPage, RecallDeliveryWindow,
};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use dagnet_store::store::types::Row;

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/runs", operation_id = "list_runs",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("limit" = Option<u32>, Query, description = "Maximum recent runs; defaults to 100, capped at 1000")),
    responses((status = 200, body = RunListing, description = "Recent runs newest first, and a marker for each row among them that can't be read"),
        (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized")), security(("bearer" = [])))]
pub(crate) async fn recent(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Query(options): Query<ReadQuery>,
) -> Result<Json<RunListing>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(logged_unreadable_runs(
        list_runs(&store, (location_id, &target), options.limit.unwrap_or(100)).await?,
        (location_id, &target),
    )))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/runs/{run_id}/nodes",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path)),
    responses((status = 200, body = Vec<RunNodeRecord>), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized"), (status = 404, description = "Run not found")),
    security(("bearer" = [])))]
pub(crate) async fn nodes(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target, run_id)): Path<(Uuid, String, Uuid)>,
) -> Result<Json<Vec<RunNodeRecord>>, ApiError> {
    require_location(&identity, location_id)?;
    require_resource(&store, (location_id, &target), (ReadResource::Run, run_id)).await?;
    Ok(Json(list_run_nodes::<SqlRunHost>(&store, run_id).await?))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/runs/{run_id}/invocations",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path),
        ("limit" = Option<u32>, Query, description = "Maximum invocation namespaces; defaults to 100, capped at 1000")),
    responses((status = 200, body = Vec<serde_json::Value>), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized"), (status = 404, description = "Run not found")),
    security(("bearer" = [])))]
pub(crate) async fn invocations(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target, run_id)): Path<(Uuid, String, Uuid)>,
    Query(options): Query<ReadQuery>,
) -> Result<Json<Vec<Row>>, ApiError> {
    require_location(&identity, location_id)?;
    require_resource(&store, (location_id, &target), (ReadResource::Run, run_id)).await?;
    let namespaces = run_namespaces(&store, run_id).await?;
    Ok(Json(
        list_recall_invocations(&store, &namespaces, options.limit.unwrap_or(100)).await?,
    ))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/runs/{run_id}/recall/{view}", operation_id = "read_run_recall",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path),
        ("view" = String, Path), ("invocation" = String, Query, description = "Exact scheduler or run process invocation ID"),
        ("limit" = Option<u32>, Query, description = "Maximum rows; defaults to 100, capped at 1000")),
    responses((status = 200, body = Vec<serde_json::Value>), (status = 400, description = "Unknown Recall view"),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 404, description = "Run or invocation not found")), security(("bearer" = [])))]
pub(crate) async fn recall(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path(RunRecallPath {
        location_id,
        target,
        run_id,
        view,
    }): Path<RunRecallPath>,
    Query(options): Query<RunRecallQuery>,
) -> Result<Json<Vec<Row>>, ApiError> {
    require_location(&identity, location_id)?;
    require_resource(&store, (location_id, &target), (ReadResource::Run, run_id)).await?;
    let namespaces = run_namespaces(&store, run_id).await?;
    if !namespaces.iter().any(|namespace| {
        options.invocation == *namespace || options.invocation.starts_with(&format!("{namespace}/"))
    }) {
        return Err(ApiError {
            status: StatusCode::NOT_FOUND,
            message: "run invocation not found".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(Json(
        read_recall_view(
            &store,
            (&view, &options.invocation),
            options.limit.unwrap_or(100),
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/recall-deliveries", operation_id = "list_recall_deliveries",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("since" = chrono::DateTime<chrono::Utc>, Query, description = "Runs that ended at or after this time")),
    responses((status = 200, body = Vec<RecallDeliveryInvocation>), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized")), security(("bearer" = [])))]
pub(crate) async fn recall_deliveries(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Query(options): Query<RecallDeliveriesQuery>,
) -> Result<Json<Vec<RecallDeliveryInvocation>>, ApiError> {
    require_location(&identity, location_id)?;
    let window = RecallDeliveryWindow {
        since: options.since,
        after: None,
        limit: None,
        run_log_days: None,
    };
    Ok(Json(
        list_recall_deliveries::<SqlRunHost>(&store, (location_id, &target), &window)
            .await?
            .invocations,
    ))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/recall-deliveries/runs", operation_id = "list_recall_delivery_runs",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("since" = chrono::DateTime<chrono::Utc>, Query, description = "Runs that ended at or after this time"),
        ("after_ended_at" = Option<chrono::DateTime<chrono::Utc>>, Query, description = "The end of the run the previous page's `next` named"),
        ("after_run_id" = Option<Uuid>, Query, description = "The run the previous page's `next` named"),
        ("after_listed_at" = Option<chrono::DateTime<chrono::Utc>>, Query, description = "When the listing's first page was read, as the previous page's `next` gave it")),
    responses((status = 200, body = RecallDeliveryRunsPage), (status = 400, description = "Invalid page position"),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized")),
    security(("bearer" = [])))]
pub(crate) async fn recall_delivery_runs(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(facts)): (Extension<TokenIdentity>, Extension<ServerFacts>),
    Path((location_id, target)): Path<(Uuid, String)>,
    Query(options): Query<RecallDeliveryRunsQuery>,
) -> Result<Json<RecallDeliveryRunsPage>, ApiError> {
    require_location(&identity, location_id)?;
    let after: Option<RecallDeliveryRunCursor> = match (
        options.after_ended_at,
        options.after_run_id,
        options.after_listed_at,
    ) {
        (Some(ended_at), Some(run_id), Some(listed_at)) => Some(RecallDeliveryRunCursor {
            ended_at,
            run_id,
            listed_at,
        }),
        (None, None, None) => None,
        _ => {
            return Err(ApiError {
                status: StatusCode::BAD_REQUEST,
                message:
                    "after_ended_at, after_run_id and after_listed_at name a page position together"
                        .into(),
                decision_id: None,
                code: None,
                field: None,
                cause: None,
            });
        }
    };
    let window = RecallDeliveryWindow {
        since: options.since,
        after,
        limit: Some(RECALL_DELIVERY_RUNS_PER_PAGE),
        run_log_days: Some(facts.run_logs.days()),
    };
    Ok(Json(
        list_recall_deliveries::<SqlRunHost>(&store, (location_id, &target), &window).await?,
    ))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/recall-deliveries/page", operation_id = "read_recall_delivery_page",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("invocation" = String, Query, description = "A run process invocation the delivery listing named"),
        ("table" = Option<String>, Query, description = "The table the previous page's `next` named"),
        ("offset" = Option<u64>, Query, description = "The offset the previous page's `next` named")),
    responses((status = 200, body = RecallDeliveryPage), (status = 400, description = "Invalid page position"),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 404, description = "Invocation not found")), security(("bearer" = [])))]
pub(crate) async fn recall_delivery_page(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Query(options): Query<RecallDeliveryPageQuery>,
) -> Result<Json<RecallDeliveryPage>, ApiError> {
    require_location(&identity, location_id)?;
    let after = options.table.map(|table| RecallDeliveryCursor {
        table,
        offset: options.offset.unwrap_or(0),
    });
    read_recall_delivery_page(&store, (location_id, &target), (&options.invocation, after))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError {
            status: StatusCode::NOT_FOUND,
            message: "run invocation not found".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })
}

/// The run's scheduler and worker invocations, read in their own transaction.
async fn run_namespaces(store: &ControlStore, run_id: Uuid) -> Result<Vec<String>, ApiError> {
    let (transaction, namespaces) =
        run_invocations(begin(store, TransactionMode::Read).await?, run_id).await?;
    commit(transaction).await?;
    Ok(namespaces)
}
