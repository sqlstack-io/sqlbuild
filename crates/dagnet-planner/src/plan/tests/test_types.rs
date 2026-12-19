use crate::plan::models::{CorePlan, Cycle};

/// Each node's upstream nodes.
pub(crate) type Upstream = &'static [&'static [usize]];

pub(crate) struct GraphTestCase {
    pub(crate) description: &'static str,
    pub(crate) upstream: Upstream,
    pub(crate) expected_upstream: Vec<Vec<usize>>,
    pub(crate) expected_downstream: Vec<Vec<usize>>,
}

pub(crate) struct WavesTestCase {
    pub(crate) description: &'static str,
    pub(crate) upstream: Upstream,
    pub(crate) selected: &'static [bool],
    pub(crate) expected_waves: Result<Vec<Vec<usize>>, Cycle>,
}

pub(crate) struct InvalidationTestCase {
    pub(crate) description: &'static str,
    pub(crate) upstream: Upstream,
    pub(crate) changed: &'static [usize],
    pub(crate) expected_invalidated: Vec<usize>,
}

pub(crate) struct OrderTestCase {
    pub(crate) description: &'static str,
    pub(crate) upstream: &'static [(&'static str, &'static [&'static str])],
    pub(crate) expected_order: Result<Vec<&'static str>, Vec<&'static str>>,
}

pub(crate) struct CorePlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) upstream: &'static [(&'static str, &'static [&'static str])],
    pub(crate) expected_plan: Result<CorePlan<&'static str>, Vec<&'static str>>,
}

pub(crate) struct InvalidationScalingTestCase {
    pub(crate) description: &'static str,
    pub(crate) sources: usize,
    pub(crate) expected_max_duration: std::time::Duration,
}

pub(crate) struct WavesScalingTestCase {
    pub(crate) description: &'static str,
    pub(crate) width: usize,
    pub(crate) expected_max_duration: std::time::Duration,
}
