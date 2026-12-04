//! Table rows for the ad-hoc planner.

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
        sqlbuild_orchestration::runs::models::SelectionField,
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

/// Command tokens and the run IDs their selectors name.
pub(super) struct RunSelectorIdsTestCase {
    pub(super) description: &'static str,
    pub(super) texts: &'static [&'static str],
    pub(super) expected_ids: &'static [&'static str],
}

/// Each member a group build splits into, with the command that builds it alone.
pub(crate) type ExpectedMemberCommands = &'static [(&'static str, &'static [&'static str])];

/// A group split as the test compares it: the group and each member with its command.
pub(crate) type SplitCommands<'a> = Option<(&'a str, Vec<(&'a str, Vec<&'a str>)>)>;

pub(crate) struct GroupMemberCommandTestCase {
    pub(crate) description: &'static str,
    pub(crate) command: &'static [&'static str],
    /// The group and each member that selects a node, with its command; `None` when the command is no build of one group.
    pub(crate) expected_commands: Option<(&'static str, ExpectedMemberCommands)>,
}
