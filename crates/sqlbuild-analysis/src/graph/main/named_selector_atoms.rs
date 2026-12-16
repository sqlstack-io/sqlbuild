use sqlbuild_selector_syntax::selector::constants::{
    INTERSECTION_SEPARATOR, JOB_GROUP_KIND, JOB_KIND, NODE_KIND_KIND, PATH_KIND, TAG_KIND,
};
use sqlbuild_selector_syntax::selector::models::ParsedSelector;

/// The atoms of `selection` that name one node: bare or typed names, without `+`, globs, tags, paths, jobs or kinds.
#[must_use]
pub fn named_selector_atoms(selection: &str) -> Vec<String> {
    selection
        .split(char::is_whitespace)
        .flat_map(|token| token.split(INTERSECTION_SEPARATOR))
        .filter(|atom| names_one_node(atom))
        .map(str::to_owned)
        .collect()
}

fn names_one_node(atom: &str) -> bool {
    match sqlbuild_selector_syntax::selector::main::parse_selector::parse_selector(atom) {
        Ok(ParsedSelector::Kind {
            kind,
            value,
            upstream: false,
            downstream: false,
        }) => {
            ![
                TAG_KIND,
                PATH_KIND,
                JOB_KIND,
                JOB_GROUP_KIND,
                NODE_KIND_KIND,
            ]
            .contains(&kind.as_str())
                && !crate::graph::_helpers::selectors::is_pattern(&value)
        }
        _ => false,
    }
}
