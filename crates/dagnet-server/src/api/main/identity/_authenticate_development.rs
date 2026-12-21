//! Development person requests: `local_request` already confined them to an accepted host and origin.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};

pub(in crate::api) async fn authenticate_development(
    State(principal_id): State<Uuid>,
    mut request: Request,
    next: Next,
) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip().to_canonical());
    request.extensions_mut().insert(AuditContext {
        actor: format!("principal:{principal_id}"),
        granting_role: "development".into(),
        request_id: Uuid::now_v7(),
        ip_address: peer,
    });
    request
        .extensions_mut()
        .insert(AuthenticatedPerson(principal_id, None));
    crate::health::main::note_request::note_request(|timings| {
        *timings
            .person_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(principal_id);
    });
    next.run(request).await
}
