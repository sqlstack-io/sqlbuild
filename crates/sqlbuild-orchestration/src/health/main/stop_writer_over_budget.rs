//! Whether SQLBuild stops a control-store writer over its budget.

use dagnet_store::store::models::WriterHolder;

use crate::health::constants::WRITER_CUTOFF_VARIABLE;

/// In this crate's tests, and where `SQLBUILD_WRITER_CUTOFF=1`, a writer over budget stops and rolls back.
pub(crate) fn stop_writer_over_budget(_writer: &WriterHolder) -> bool {
    cfg!(test) || std::env::var(WRITER_CUTOFF_VARIABLE).as_deref() == Ok("1")
}
