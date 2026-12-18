//! The callbacks a run calls.

use crate::runs::models::LoadedTable;

/// Called once for each table of a run with its load as the run's report records it, and the run's required tables it is: as each table SQLLoad loads finishes, then for each table it blocked or never reached once the load ends.
pub type TableHeard = std::sync::Arc<dyn Fn(&LoadedTable, &[String]) + Send + Sync>;
