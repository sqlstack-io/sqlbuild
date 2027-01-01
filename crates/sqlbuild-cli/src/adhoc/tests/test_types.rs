//! Table rows for the ad-hoc planner.

use sqlbuild_orchestration::runs::types::JobGroupBuild;

/// A command, and the exact keys and settings it plans to, or a fragment of its refusal.
pub(super) struct AdhocPlanTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_plan: Result<(&'static [&'static str], serde_json::Value), &'static str>,
}

/// A build command, and the keys it selects, the jobs it pins and their build-wide settings, or how it is refused.
pub(super) struct JobPinTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_plan: Result<
        (
            &'static [&'static str],
            serde_json::Value,
            serde_json::Value,
        ),
        &'static str,
    >,
}

/// A build naming jobs that reach one function, and each job's pinned selection and settings, or the refusal's first clause.
pub(super) struct FunctionPinTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) expected_plan: Result<serde_json::Value, &'static str>,
}

/// A selection as typed, and the keys it selects or how `sqb` refuses it.
pub(super) struct SelectionEvaluationTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static str,
    pub(super) exclude: &'static str,
    pub(super) expected_evaluation: Result<&'static [&'static str], ExpectedProblem>,
}

/// A refusal's code and message, the `(field, token, start, end)` it comes from, and the suggested replacements.
pub(super) type ExpectedProblem = (
    Option<&'static str>,
    &'static str,
    Option<(
        dagnet_server::runs::models::SelectionField,
        &'static str,
        u32,
        u32,
    )>,
    &'static [&'static str],
);

/// One selector type's values, and how many nodes each selects.
pub(super) struct VocabularyTestCase {
    pub(super) description: &'static str,
    /// Which of the vocabulary's lists the case reads.
    pub(super) entries_of: fn(
        &sqlbuild_orchestration::runs::models::SelectionVocabulary,
    ) -> &[sqlbuild_orchestration::runs::models::VocabularyEntry],
    pub(super) expected_entries: &'static [(&'static str, u64)],
}

/// A refused selection, its error code and the part `(text, index, type, value)` it reports.
pub(super) struct RefusedPartTestCase {
    pub(super) description: &'static str,
    /// `select`, optionally followed by ` --exclude ` and the exclude text.
    pub(super) select: &'static str,
    pub(super) expected_code: Option<&'static str>,
    pub(super) expected_refused: Option<(&'static str, u32, &'static str, &'static str)>,
}

/// A command and the past runs its selectors name, and the keys it freezes or how it is refused.
pub(super) struct RunSelectorPlanTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_selection: Result<&'static [&'static str], &'static str>,
}

/// A command that may select from a past run, and the settings it plans with or why it is refused.
pub(super) struct InheritedSettingsTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    /// The planned settings as JSON, or a fragment of the refusal.
    pub(super) expected_settings: Result<&'static str, &'static str>,
}

/// A command selecting from a windowed past run, and whether its plan counts the window as taken from that run.
pub(super) struct InheritedWindowTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_inherited: bool,
}

/// A local command line, and what inheritance makes of it: the command it runs, none when it starts from no past run, or a fragment of the refusal.
pub(super) struct InheritedArgvTestCase {
    pub(super) description: &'static str,
    pub(super) argv: &'static [&'static str],
    pub(super) expected_argv: Result<Option<&'static [&'static str]>, &'static str>,
}

/// A command selecting from a past run launched with `--warehouse BIG`, and the command it runs.
pub(super) struct InheritedCommandTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_command: &'static [&'static str],
}

/// Command tokens and the run IDs their selectors name.
pub(super) struct RunSelectorIdsTestCase {
    pub(super) description: &'static str,
    pub(super) texts: &'static [&'static str],
    pub(super) expected_ids: &'static [&'static str],
}

/// A rerun of the `reports` group run's failures, given what it failed and which members ran each audit.
pub(crate) struct GroupAuditRerunTestCase {
    pub(crate) description: &'static str,
    /// The rerun's command, which names the group and the past run `01a1d3b9`.
    pub(crate) command: &'static [&'static str],
    pub(crate) failed: &'static [&'static str],
    pub(crate) ran_by: &'static [(&'static str, &'static [&'static str])],
    /// The members' builds, or the refusal.
    pub(crate) expected_grouping: Result<JobGroupBuild, &'static str>,
}

pub(crate) struct GroupMemberCommandTestCase {
    pub(crate) description: &'static str,
    pub(crate) command: &'static [&'static str],
    /// `None` when the command is no build or resolves to no group.
    pub(crate) expected_grouping: Option<JobGroupBuild>,
}

/// A build naming jobs with no group, over orders jobs whose models read each other.
pub(crate) struct NamedJobsTestCase {
    pub(crate) description: &'static str,
    pub(crate) command: &'static [&'static str],
    /// `None` when the build stays one ad hoc build.
    pub(crate) expected_grouping: Option<JobGroupBuild>,
}

/// A refused command and the word its refusal comes from: index, word, and UTF-16 range in it.
pub(super) struct RefusedWordTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_location: Option<(u32, &'static str, u32, u32)>,
}

/// A run verb selecting from a past run: whether it reads past runs, and the warehouse its plan takes from that run.
pub(super) struct RunVerbInheritanceTestCase {
    pub(super) description: &'static str,
    pub(super) command: &'static [&'static str],
    pub(super) expected_reads_past_runs: bool,
    pub(super) expected_warehouse: &'static str,
}

pub(super) struct CheckJobsTestCase {
    pub(super) description: &'static str,
    /// Each named job's pins, or the refusal's first clause.
    pub(super) expected_jobs: Result<serde_json::Value, &'static str>,
}
