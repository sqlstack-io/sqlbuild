//! Establish schema-isolated PostgreSQL LISTEN before subscribing clients or declaring recovery.

use crate::store::_helpers::database::prefixed;
use crate::store::errors::ControlError;

/// A listener on the schema's change channel and on its probe channel, where the change relay notifies itself to check that the session still receives.
pub(crate) async fn listen_changes(
    (pool, prefix): (&sqlx_postgres::PgPool, &str),
) -> Result<sqlx_postgres::PgListener, ControlError> {
    let (changes, probes): (String, String) = sqlx_core::query_as::query_as(&prefixed(
        "SELECT '{prefix}changes_' || md5(current_schema()), '{prefix}changes_probe_' || md5(current_schema())",
        prefix,
    ))
    .fetch_one(pool)
    .await?;
    let mut listener = sqlx_postgres::PgListener::connect_with(pool).await?;
    listener
        .listen_all([changes.as_str(), probes.as_str()])
        .await?;
    Ok(listener)
}
