use crate::rule_results::models::{RuleFinding, RulesBreakdown};

pub(crate) struct HintTestCase {
    pub(crate) description: &'static str,
    pub(crate) paths: Vec<&'static str>,
    pub(crate) expected_hint: Option<&'static str>,
}

pub(crate) struct ResultTestCase {
    pub(crate) description: &'static str,
    pub(crate) json_output: bool,
    pub(crate) expected_text: &'static str,
}

pub(crate) struct ProgressTestCase {
    pub(crate) description: &'static str,
    /// Time, rules and findings of the built-in rules.
    pub(crate) built_in: (i64, usize, usize),
    /// Time, rules and findings of the project's own rules.
    pub(crate) custom: (i64, usize, usize),
    pub(crate) skipped_rules: Option<Vec<String>>,
    pub(crate) verbose: Option<RulesBreakdown>,
    pub(crate) expected_facts: &'static str,
    pub(crate) expected_details: Vec<&'static str>,
}

pub(crate) struct GroupTestCase {
    pub(crate) description: &'static str,
    pub(crate) findings: Vec<RuleFinding>,
    pub(crate) expected_codes: Vec<&'static str>,
    pub(crate) expected_messages: Vec<&'static str>,
}

pub(crate) struct RuleRunLineTestCase<'a> {
    pub(crate) description: &'static str,
    pub(crate) selector: &'static str,
    /// The selected rules' codes and slugs.
    pub(crate) rules: &'a [(String, String)],
    pub(crate) elapsed_ms: i64,
    pub(crate) findings: usize,
    pub(crate) expected_line: &'static str,
}
