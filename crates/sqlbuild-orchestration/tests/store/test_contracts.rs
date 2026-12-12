//! Recall storage integration contracts for SQLite and PostgreSQL.

#[path = "answer_deadline/test_contracts.rs"]
mod answer_deadline;
#[path = "answer_deadline/helpers.rs"]
pub(crate) mod answer_deadline_helpers;
#[path = "clock/helpers.rs"]
pub(crate) mod clock_helpers;
#[path = "faults/helpers.rs"]
pub(crate) mod fault_helpers;
#[path = "faults/test_types.rs"]
pub(crate) mod fault_types;
#[path = "recall/helpers.rs"]
pub(crate) mod helpers;
#[path = "leases/helpers.rs"]
pub(crate) mod lease_helpers;
#[path = "logical_state/helpers.rs"]
pub(crate) mod logical_state;
#[path = "pool_size/test_contracts.rs"]
mod pool_size;
#[path = "replicas/helpers.rs"]
pub(crate) mod replica_helpers;
#[path = "schema/test_contracts.rs"]
pub(crate) mod schema;
#[path = "session_limits/test_contracts.rs"]
mod session_limits;
#[path = "helpers.rs"]
pub(crate) mod store_helpers;
#[path = "test_types.rs"]
pub(crate) mod store_test_types;
#[path = "teardown/test_contracts.rs"]
mod teardown;
#[path = "recall/test_contract.rs"]
mod test_contract;
#[path = "recall/test_run_statements.rs"]
mod test_run_statements;
#[path = "recall/test_types.rs"]
mod test_types;
#[path = "recall/test_views.rs"]
mod test_views;
#[path = "url_file/test_contracts.rs"]
mod url_file;
#[path = "writer_queue/test_contracts.rs"]
mod writer_queue;
