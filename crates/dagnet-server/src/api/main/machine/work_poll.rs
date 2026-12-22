//! Locations may poll and complete only their own work; enqueueing stays a trusted-owner action.

use crate::api::main::machine::require_location::require_location;
use crate::platform::models::LocationWorkPoll;

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::JsonBody;

use crate::api::main::machine::_record_work_refusal::record_work_refusal;
use crate::api::models::RequestId;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

pub fn work_poll<
    T: serde::Serialize + Send + 'static,
    F: Future<Output = Result<Option<T>, ControlError>> + Send + 'static,
>(
    handle: impl Fn(ControlStore, Uuid, LocationWorkPoll) -> F + Copy + Send + Sync + 'static,
) -> axum::routing::MethodRouter<ControlStore> {
    axum::routing::post(
        move |(State(store), Extension(identity)): (
            State<ControlStore>,
            Extension<TokenIdentity>,
        ),
              Path(location_id): Path<Uuid>,
              (request_id, peer): (
            Option<Extension<RequestId>>,
            Option<Extension<ConnectInfo<SocketAddr>>>,
        ),
              JsonBody(poll): JsonBody<LocationWorkPoll>| async move {
            require_location(&identity, location_id)?;
            let target = poll.target.clone();
            let claim = handle(store.clone(), location_id, poll).await;
            if let Err(ControlError::UnregisteredInstance(_)) = &claim {
                let refused = (
                    request_id.map_or_else(Uuid::now_v7, |Extension(RequestId(id))| id),
                    peer.map(|Extension(ConnectInfo(peer))| peer.ip().to_canonical()),
                );
                drop(record_work_refusal(&store, (location_id, &target), refused).await);
            }
            Ok::<Json<Option<T>>, ApiError>(Json(claim?))
        },
    )
}
