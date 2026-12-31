use crate::api::models::ServerFacts;
use crate::runs::models::SqlRunHost;
use axum::extract::Path;
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::api::main::machine::require_run_process::require_run_process;
use dagnet_server::runs::models::HeartbeatResponse;
use uuid::Uuid;

#[utoipa::path(post, path = "/api/runs/{run_id}/heartbeat", params(("run_id" = Uuid, Path)),
    responses((status = 200, body = HeartbeatResponse), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Run not authorized")), security(("bearer" = [])))]
pub(crate) async fn heartbeat(
    Extension(store): Extension<dagnet_server::health::models::Liveness>,
    (Extension(identity), Extension(facts)): (Extension<TokenIdentity>, Extension<ServerFacts>),
    Path(run_id): Path<Uuid>,
) -> Result<Json<HeartbeatResponse>, ApiError> {
    let claim_id = require_run_process(&identity, run_id)?;
    Ok(Json(
        store
            .heartbeat::<SqlRunHost>((run_id, claim_id), facts.stale_claim_timeout)
            .await?,
    ))
}
