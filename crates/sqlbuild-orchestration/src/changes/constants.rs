//! The hooks SQLBuild installs on every control store it opens.

use crate::changes::_helpers::resolve_changes::resolve_changes;
use crate::health::main::log_long_writer_hold::log_long_writer_hold;
use crate::store::models::StoreHost;

/// SQLBuild's change resolution and its long-writer-hold log line.
pub(crate) const SQLBUILD_STORE_HOST: StoreHost = StoreHost {
    resolve: resolve_changes,
    log_long_hold: log_long_writer_hold,
};
