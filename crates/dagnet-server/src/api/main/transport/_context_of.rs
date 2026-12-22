use axum::extract::{ConnectInfo, Request};
use dagnet_auth::credentials::models::AuditContext;
use std::net::SocketAddr;
use uuid::Uuid;
/// The sign-in guard's context, or one built from the socket peer where no guard ran.
pub(in crate::api) fn context_of(request: &Request) -> AuditContext {
    request
        .extensions()
        .get::<AuditContext>()
        .cloned()
        .unwrap_or_else(|| AuditContext {
            actor: "anonymous".into(),
            granting_role: "authentication".into(),
            request_id: Uuid::now_v7(),
            ip_address: request
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(peer)| peer.ip().to_canonical()),
        })
}
