//! How a local build splits over the job groups its selection names, read from the project's own compiled publication instead of a server's.

use sqlbuild_orchestration::runs::models::{PlannerResource, PublishedJobs};
use sqlbuild_orchestration::runs::types::{JobGroupBuild, PastRuns};

use crate::adhoc::_helpers::group_members::grouped_build;
use crate::adhoc::_helpers::publication::IndexedPublication;

/// How `command` builds the job groups it selects among `resources` and `jobs`, exactly as a server launch splits it; `None` when it is no build or names no group. A local build has no past runs to select from.
pub fn local_group_build(
    (resources, jobs): (Vec<PlannerResource>, PublishedJobs),
    command: &[String],
) -> Result<Option<JobGroupBuild>, String> {
    let publication = IndexedPublication::new(resources, jobs);
    grouped_build(&publication, command, &PastRuns::new())
}
