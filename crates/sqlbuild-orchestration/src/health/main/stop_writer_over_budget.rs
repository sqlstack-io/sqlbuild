//! Whether SQLBuild stops a control-store writer over its budget.

use dagnet_store::store::models::WriterHolder;

use crate::health::constants::WRITER_CUTOFF_VARIABLE;
use crate::runs::constants::MEMBER_RETRY_OPERATION;

/// Where `SQLBUILD_WRITER_CUTOFF=1`, and for a member retry in this crate's tests, a writer over budget stops and rolls back.
pub(crate) fn stop_writer_over_budget(writer: &WriterHolder) -> bool {
    (cfg!(test) && writer.operation_name() == MEMBER_RETRY_OPERATION)
        || std::env::var(WRITER_CUTOFF_VARIABLE).as_deref() == Ok("1")
}
