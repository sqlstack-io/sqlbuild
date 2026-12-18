//! The hooks SQLBuild installs on every control store it opens.

use crate::changes::_helpers::resolve_changes::resolve_changes;
use crate::health::main::log_long_writer_hold::log_long_writer_hold;
use crate::health::main::log_server_line::log_server_line;
use dagnet_store::store::models::StoreHost;

/// SQLBuild's `sqb_` tables and writer lock, its change resolution, its long-writer-hold log line and its server log.
pub(crate) const SQLBUILD_STORE_HOST: StoreHost = StoreHost {
    prefix: "sqb_",
    writer_lock: (1936810572, 1),
    resolve: resolve_changes,
    log_long_hold: log_long_writer_hold,
    log_line: log_server_line,
};
