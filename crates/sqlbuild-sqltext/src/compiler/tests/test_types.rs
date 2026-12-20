use crate::compiler::models::{InterpolationRead, NestingFailure};
use crate::compiler::types::InterpolationHost;
use std::collections::BTreeMap;

pub(crate) struct ModelHeaderTokenizationTestCase {
    pub(crate) description: &'static str,
    pub(crate) run: fn() -> bool,
    pub(crate) expected_success: bool,
}

pub(crate) struct ModelHeaderMatchTestCase {
    pub(crate) description: &'static str,
    pub(crate) contents: &'static str,
    pub(crate) expected_offsets: Option<(usize, usize, usize)>,
}

pub(crate) struct DeclarationReferenceScanTestCase {
    pub(crate) description: &'static str,
    pub(crate) sql: &'static str,
    /// References spelled `kind:name[.member]@start..end, ...` in code points.
    pub(crate) expected_references: Option<&'static str>,
}

pub(crate) struct HeaderNestingTestCase {
    pub(crate) description: &'static str,
    /// The header is `prefix`, `open` repeated `depth` times, `1`, `close` as often, then `suffix`.
    pub(crate) prefix: &'static str,
    pub(crate) open: &'static str,
    pub(crate) close: &'static str,
    pub(crate) suffix: &'static str,
    pub(crate) depth: usize,
    /// The header position of the container past the limit; `None` when the header parses.
    pub(crate) expected_error_position: Option<usize>,
}

pub(crate) struct HeaderNestingLocationTestCase {
    pub(crate) description: &'static str,
    pub(crate) error: &'static str,
    pub(crate) header: &'static str,
    pub(crate) header_line: usize,
    pub(crate) expected_failure: Option<NestingFailure>,
}

pub(crate) struct InterpolationTestCase {
    pub(crate) description: &'static str,
    pub(crate) sql: &'static str,
    pub(crate) context: bool,
    pub(crate) expected_sql: Result<&'static str, &'static str>,
}

pub(crate) struct InterpolationFactsTestCase {
    pub(crate) description: &'static str,
    pub(crate) sql: &'static str,
    pub(crate) expected_spans: Vec<[usize; 4]>,
    pub(crate) expected_reads: Vec<InterpolationRead>,
}

/// Variables, environment and context for interpolation tests.
pub(crate) struct MapHost {
    pub(crate) variables: BTreeMap<&'static str, Result<&'static str, &'static str>>,
    pub(crate) environment: BTreeMap<&'static str, &'static str>,
    pub(crate) context: Option<BTreeMap<&'static str, Option<&'static str>>>,
}

impl InterpolationHost for MapHost {
    fn variable(&self, name: &str) -> Option<Result<String, String>> {
        self.variables
            .get(name)
            .map(|value| value.map(str::to_owned).map_err(str::to_owned))
    }

    fn variable_names(&self) -> Vec<String> {
        self.variables
            .keys()
            .map(|name| (*name).to_owned())
            .collect()
    }

    fn environment(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.environment.get(name).map(|value| (*value).to_owned()))
    }

    fn context_allowed(&self) -> bool {
        self.context.is_some()
    }

    fn context(&self, name: &str) -> Option<Option<String>> {
        self.context
            .as_ref()?
            .get(name)
            .map(|value| value.map(str::to_owned))
    }

    fn context_names(&self) -> Vec<String> {
        self.context
            .iter()
            .flat_map(BTreeMap::keys)
            .map(|name| (*name).to_owned())
            .collect()
    }
}

pub(super) struct EntrySpanTestCase {
    pub(super) description: &'static str,
    pub(super) contents: &'static str,
    pub(super) expected_span: Result<Option<(usize, usize)>, &'static str>,
}

pub(super) struct HeaderWordTestCase {
    pub(super) description: &'static str,
    pub(super) word: &'static str,
    pub(super) expected_value: crate::compiler::models::HeaderWord,
}

pub(super) struct OutputColumnsTestCase {
    pub(super) description: &'static str,
    pub(super) contents: &'static str,
    pub(super) implicit_aliases: bool,
    pub(super) expected_columns: Vec<(&'static str, [usize; 4])>,
}

pub(super) struct HeaderColumnsTestCase {
    pub(super) description: &'static str,
    pub(super) contents: &'static str,
    pub(super) header_start: usize,
    pub(super) header_end: usize,
    pub(super) expected_body: (usize, usize),
    pub(super) expected_entries: Vec<(&'static str, [usize; 4])>,
    pub(super) expected_locations: Vec<(&'static str, [usize; 4])>,
}

pub(crate) struct HeaderStringTestCase {
    pub(crate) description: &'static str,
    pub(crate) header: &'static str,
    /// Map keys, or `[index]` list items, leading to the string value.
    pub(crate) path: &'static [&'static str],
    pub(crate) expected_value: Result<&'static str, &'static str>,
}

pub(super) struct SinkHeaderTestCase {
    pub(super) description: &'static str,
    pub(super) header: &'static str,
    /// The parsed header, when it parses.
    pub(super) expected_value: Option<crate::compiler::models::AuthoredValue>,
    /// The parser's error, when it refuses the header.
    pub(super) expected_error: Option<&'static str>,
}
