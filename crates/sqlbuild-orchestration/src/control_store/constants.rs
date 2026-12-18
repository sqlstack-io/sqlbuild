//! SQLBuild's control-store pool sizing.

use crate::changes::main::resolve_changes::resolve_changes;
use crate::health::main::log_server_line::log_server_line;
use crate::health::main::stop_writer_over_budget::stop_writer_over_budget;
use dagnet_store::store::models::StoreHost;
use dagnet_store::writer_summary::main::log_long_writer_hold::log_long_writer_hold;

/// The connections a server's default pool adds for each worker its launchers may run at once.
pub(crate) const POOL_CONNECTIONS_PER_WORKER: u32 = 2;

/// SQLBuild's `sqb_` tables and writer lock, its change resolution, its log line for a writer hold over budget, when such a writer stops, and its server log.
pub(crate) const SQLBUILD_STORE_HOST: StoreHost = StoreHost {
    prefix: "sqb_",
    writer_lock: (1936810572, 1),
    resolve: resolve_changes,
    log_long_hold: log_long_writer_hold,
    stop_over_budget: stop_writer_over_budget,
    log_line: log_server_line,
};
