//! Why the pool's wait ran out. sqlx retries a refused, full or starting database until the wait ends and keeps none of its errors, so the pool can only say it timed out.

use sqlx_core::connection::Connection;

use crate::health::constants::DIAGNOSIS_CONNECT_TIMEOUT;
use crate::health::main::control_cause::control_cause;
use crate::health::models::{ControlTarget, ServerHealth};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;

/// Open one connection the way the pool does, close it at once, and record what refused it, so health names the database's own reason rather than "can't reach" or a busy pool; a database that accepts it leaves the pool's own reading. Only the probe calls this, once in a round that met the wait, so a failing database gets at most one extra connection attempt per health interval.
pub(crate) async fn diagnose_pool_wait(store: &ControlStore, health: &ServerHealth) {
    let ControlStore::Postgres(pool) = store else {
        return;
    };
    let options = pool.connect_options();
    let attempt = tokio::time::timeout(
        DIAGNOSIS_CONNECT_TIMEOUT,
        sqlx_postgres::PgConnection::connect_with(&options),
    )
    .await;
    let cause = match attempt {
        Ok(Ok(connection)) => {
            drop(tokio::time::timeout(DIAGNOSIS_CONNECT_TIMEOUT, connection.close()).await);
            None
        }
        Ok(Err(error)) => control_cause(
            &ControlError::Database(error),
            (&ControlTarget::default(), false),
        ),
        // No answer in time: the database can't be reached, which is what the pool says already.
        Err(_) => None,
    };
    health.note_pool_wait(cause);
}
