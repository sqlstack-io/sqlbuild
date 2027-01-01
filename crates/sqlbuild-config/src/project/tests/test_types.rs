use crate::project::errors::ConfigFailure;
use crate::project::models::{ChangesConfig, ControlConfig, DynamicConfig, ReviewConfig};

pub(super) struct ProjectFailureTestCase {
    pub(super) description: &'static str,
    pub(super) project: &'static str,
    pub(super) local: &'static str,
    pub(super) expected_failure: Option<ConfigFailure>,
}

pub(super) struct GuidanceTestCase {
    pub(super) description: &'static str,
    pub(super) rendered: (String, String),
    pub(super) expected_note: &'static str,
    pub(super) expected_help: &'static str,
}

pub(crate) struct GitBaseRefTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_base_ref: Option<&'static str>,
    pub(crate) expected_since_include: &'static [&'static str],
}

pub(crate) struct ChangesConfigTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_config: ChangesConfig,
}

pub(crate) struct ProjectAcceptedTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_failure: Option<&'static str>,
}

pub(crate) struct ControlConfigTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_config: ControlConfig,
}

pub(crate) struct ReviewConfigTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_config: ReviewConfig,
}

pub(crate) struct ReviewConfigErrorTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_fragment: &'static str,
}

pub(crate) struct JobConcurrencyLimitsTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) target: Option<&'static str>,
    pub(crate) expected_job_concurrency_limits: &'static [(&'static str, u32)],
}

pub(crate) struct JobConcurrencyLimitsErrorTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) local: &'static str,
    pub(crate) expected_fragment: &'static str,
}

pub(crate) struct DynamicConfigTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_config: DynamicConfig,
}

pub(crate) struct DynamicConfigErrorTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) expected_fragment: &'static str,
}

pub(crate) struct EnvFileConfigErrorTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) local: &'static str,
    pub(crate) expected_fragment: &'static str,
}

pub(crate) struct TargetControlTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: &'static str,
    pub(crate) local: &'static str,
    /// A fragment of the loading error, or `None` when the project loads.
    pub(crate) expected_fragment: Option<&'static str>,
}

pub(super) struct FolderFailureTestCase {
    pub(super) description: &'static str,
    pub(super) project: &'static str,
    /// Configuration folder files, by path relative to the project root.
    pub(super) folder_files: &'static [(&'static str, &'static str)],
    /// The rejection rendered with the project file as `sqlbuild_project.toml`.
    pub(super) expected_message: &'static str,
}
