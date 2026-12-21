use crate::api::{
    _helpers::transport::local_request::local_request,
    main::transport::_development_authorities::development_authorities, models::DevelopmentScope,
};
use axum::{Extension, Router, middleware};
use std::sync::Arc;
pub fn guard_listener(
    application: Router,
    scope: Option<DevelopmentScope>,
    address: std::net::SocketAddr,
) -> Router {
    match scope {
        Some(scope) => {
            let accepted = Arc::new(development_authorities(address, &scope.allowed_hosts));
            application
                .layer(Extension(scope))
                .layer(middleware::from_fn_with_state(accepted, local_request))
        }
        None => application,
    }
}
