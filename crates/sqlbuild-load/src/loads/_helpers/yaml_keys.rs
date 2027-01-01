//! Keys of a composed YAML document: where a mapping writes one, and the line it starts on.

use dagnet_discovery::models::{ComposedYaml, ComposedYamlContent};

/// The start of the key `key` of the mapping `node` and its value, the last one when it repeats.
pub(crate) fn entry(composed: &ComposedYaml, node: usize, key: &str) -> Option<(usize, usize)> {
    let Some(ComposedYamlContent::Mapping(entries)) =
        composed.nodes.get(node).map(|node| &node.content)
    else {
        return None;
    };
    entries
        .iter()
        .rev()
        .find(|(name, _)| composed.nodes[*name].content.as_scalar() == Some(key))
        .map(|(name, value)| (composed.nodes[*name].start, *value))
}

/// The start of the deepest key of `path` under the mapping `node`; `None` when it writes not even the first.
pub(crate) fn deepest(composed: &ComposedYaml, mut node: usize, path: &[String]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for key in path {
        let Some((start, value)) = entry(composed, node, key) else {
            break;
        };
        found = Some(start);
        node = value;
    }
    found
}

/// The one-based line holding the char at `start`.
pub(crate) fn line_of(contents: &str, start: usize) -> usize {
    let mut line: usize = 1;
    for character in contents.chars().take(start) {
        if character == '\n' {
            line += 1;
        }
    }
    line
}
