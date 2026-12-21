//! The memory budget every SQLLoad run in this process shares.

use std::sync::OnceLock;

use sqlload::memory_budget::models::SharedBudget;

/// The process's budget, or why it couldn't be set up, decided at its first run.
static SHARED: OnceLock<Result<Option<SharedBudget>, String>> = OnceLock::new();

/// The budget SQLLoad gives this machine or container (80% of a container's limit, else half the machine's memory), shared by every load, loader and sink the process runs: each run reserves its plan from it and waits while it doesn't fit, so parallel nodes never plan past it together. `None` when the OS gives no limit, and each run then has none, as SQLLoad alone would; the error when the process's memory can't be read or the budget leaves no table room, which fails each run as SQLLoad's own budget would.
pub(crate) fn shared_memory() -> Result<Option<SharedBudget>, String> {
    SHARED.get_or_init(SharedBudget::detected).clone()
}
