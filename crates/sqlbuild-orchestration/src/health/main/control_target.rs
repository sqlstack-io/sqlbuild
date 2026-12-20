//! Where a control database URL points, for the sentences that name it.

use std::str::FromStr;

use crate::health::models::ControlTarget;
use dagnet_store::store::constants::POOL_WAIT_SECONDS;

/// The host, port and user of a PostgreSQL `url`, and the limits of a pool of `connections`; a SQLite path names none of them.
#[must_use]
pub fn control_target(url: &str, connections: u32) -> ControlTarget {
    let limits = ControlTarget {
        connections,
        wait_seconds: POOL_WAIT_SECONDS,
        ..ControlTarget::default()
    };
    if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
        return limits;
    }
    match sqlx_postgres::PgConnectOptions::from_str(url) {
        Ok(options) => ControlTarget {
            host: Some(options.get_host().to_owned()),
            port: Some(options.get_port()),
            user: Some(options.get_username().to_owned()),
            ..limits
        },
        Err(_) => limits,
    }
}
