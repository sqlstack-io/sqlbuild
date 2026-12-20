use crate::graph::tests::helpers::ResourceSpec;
use dagnet_selector_syntax::selector::models::ParsedSelector;

pub(super) struct SelectorTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_keys: &'static [(&'static str, &'static str)],
}

pub(super) struct SelectorErrorTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_error: SelectorFailure,
}

/// `(code, message, help)` of the `PlannerInputError` Python raises.
pub(super) type SelectorFailure = (&'static str, &'static str, Option<&'static str>);

pub(super) struct CloseMatchTestCase {
    pub(super) description: &'static str,
    pub(super) word: &'static str,
    pub(super) candidates: &'static [&'static str],
    pub(super) cutoff: f64,
    pub(super) expected_matches: &'static [&'static str],
}

pub(super) struct ParseSelectorTestCase {
    pub(super) description: &'static str,
    pub(super) raw: &'static str,
    pub(super) expected_selector: ParsedSelector,
}

pub(super) struct ParseSelectorErrorTestCase {
    pub(super) description: &'static str,
    pub(super) raw: &'static str,
    pub(super) expected_code: &'static str,
}

pub(super) struct SelectedNamesTestCase {
    pub(super) description: &'static str,
    pub(super) project: &'static [ResourceSpec],
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_names: &'static [&'static str],
}

pub(super) struct ProjectSelectorErrorTestCase {
    pub(super) description: &'static str,
    pub(super) project: &'static [ResourceSpec],
    pub(super) select: &'static [&'static str],
    pub(super) expected_error: SelectorFailure,
}

pub(super) struct JobSelectorTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_names: &'static [&'static str],
}

pub(super) struct JobSelectorErrorTestCase {
    pub(super) description: &'static str,
    pub(super) attached: bool,
    pub(super) select: &'static [&'static str],
    pub(super) expected_error: SelectorFailure,
}

pub(super) struct NeedsJobsTestCase {
    pub(super) description: &'static str,
    pub(super) selectors: &'static [&'static str],
    pub(super) also_known: &'static [&'static str],
    pub(super) expected_needs_jobs: bool,
}

pub(super) struct NamedAtomsTestCase {
    pub(super) description: &'static str,
    pub(super) selection: &'static str,
    pub(super) expected_atoms: &'static [&'static str],
}

pub(super) struct RunSelectorTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_keys: &'static [&'static str],
}

pub(super) struct NamedSinksTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) expected_sinks: &'static [&'static str],
}

pub(super) struct RunSelectorErrorTestCase {
    pub(super) description: &'static str,
    /// Whether the command attached audits and past runs.
    pub(super) attached: bool,
    pub(super) select: &'static [&'static str],
    pub(super) expected_error: SelectorFailure,
}

pub(super) struct RunSelectorIdsTestCase {
    pub(super) description: &'static str,
    pub(super) selectors: &'static [&'static str],
    pub(super) expected_ids: &'static [&'static str],
}
