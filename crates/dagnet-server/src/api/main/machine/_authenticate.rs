use crate::api::main::transport::_context_of::context_of;
use crate::api::main::transport::_private_cache_control::private_cache_control;
use crate::api::models::DevelopmentScope;
use crate::api::types::WorkerTokenRead;
use crate::api::{
    _helpers::machine::unauthorized::unauthorized,
    _helpers::machine::{
        record_release_refusal::record_release_refusal,
        release::{client_release, release_refusal, same_release},
    },
    main::machine::_bearer::bearer,
    models::MachineRelease,
};
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::main::tokens::authenticate_token::authenticate_token;
use dagnet_auth::credentials::models::{CredentialScope, TokenIdentity};
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
/// Authenticate a machine bearer and refuse one on another release; a location's refusal is audited, and a failed audit write never replaces the refusal it reads.
pub(in crate::api) async fn authenticate<W: WorkerTokenRead>(
    State((store, host)): State<(ControlStore, MachineRelease)>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let development = request.extensions().get::<DevelopmentScope>().cloned();
    let worker_report = request
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .is_some_and(|path| {
            matches!(
                path.as_str(),
                crate::api::constants::HEARTBEAT_PATH | crate::api::constants::RUN_EVENT_PATH
            )
        });
    let identity = match bearer(request.headers()) {
        Ok(token) => match request
            .extensions()
            .get::<W>()
            .filter(|_| worker_report)
            .cloned()
        {
            Some(handle) => handle.authenticate(token).await?,
            None => authenticate_token(&store, token).await?,
        },
        Err(_) if development.is_some() => None,
        Err(error) => return Err(error),
    };
    let identity = match identity {
        Some(identity) => {
            request = check_release(&store, host, request, &identity).await?;
            identity
        }
        None => development_identity(development.ok_or_else(unauthorized)?),
    };
    request.extensions_mut().insert(identity);
    let mut response = next.run(request).await;
    private_cache_control(&mut response);
    Ok(response)
}

fn development_identity(scope: DevelopmentScope) -> TokenIdentity {
    TokenIdentity {
        token_id: Uuid::nil(),
        scope: CredentialScope::Location {
            location_id: scope.location_id,
        },
        expires_at: chrono::DateTime::<chrono::Utc>::MAX_UTC,
    }
}

async fn check_release(
    store: &ControlStore,
    host: MachineRelease,
    request: Request,
    identity: &TokenIdentity,
) -> Result<Request, ApiError> {
    if let Err(message) = same_release(host, request.headers(), identity) {
        if let CredentialScope::Location { location_id } = identity.scope {
            let client = client_release(request.headers(), host);
            let context = context_of(&request);
            let refusal = (location_id, client.as_deref(), message.as_str());
            drop(record_release_refusal(store, &context, refusal).await);
        }
        return Err(release_refusal(message));
    }
    Ok(request)
}
