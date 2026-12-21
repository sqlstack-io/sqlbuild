use crate::api::_helpers::authentication::{
    anonymous_routes::anonymous_routes, person_routes::person_routes,
};
use crate::api::constants::LOGIN_PAGE;
use crate::api::models::ServerFacts;
use crate::authorization::models::Action;
use axum::Router;
use dagnet_server::api::models::GroupRole;
use dagnet_server::api::models::{
    AnonymousRepublish, AnonymousRunReads, ApiAuthentication, DevelopmentScope,
};
use dagnet_store::store::{errors::ControlError, models::ControlStore};
use std::net::SocketAddr;
pub(crate) async fn configure(
    store: &ControlStore,
    settings: (ApiAuthentication, (AnonymousRepublish, AnonymousRunReads)),
    address: SocketAddr,
) -> Result<
    (
        Option<DevelopmentScope>,
        Router<ControlStore>,
        Vec<GroupRole>,
    ),
    ControlError,
> {
    dagnet_server::api::main::identity::configure::configure::<Action, ServerFacts>(
        (person_routes(), anonymous_routes(store), LOGIN_PAGE),
        store,
        settings,
        address,
    )
    .await
}
