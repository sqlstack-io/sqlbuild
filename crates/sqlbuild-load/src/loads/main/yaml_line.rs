//! The line of a sources file a load's setting is written on.

use dagnet_discovery::errors::ConfigError;
use dagnet_discovery::models::{ComposedYaml, ComposedYamlContent};
use dagnet_discovery::yaml::main::compose_marks::compose_marks;

use crate::loads::_helpers::yaml_keys::{deepest, entry, line_of};
use crate::loads::constants::{LOAD_DEFAULTS_KEY, LOAD_KEY, LOADS_KEY};

/// The one-based line of the deepest key of `path` that `contents` writes for the load at `position` of `loads:`, or the `load:` when `None`: under the load, else under `load_defaults`, else the load's own line; `None` when the file writes no such load.
pub fn yaml_line(
    contents: &str,
    (position, path): (Option<usize>, &[String]),
) -> Result<Option<usize>, ConfigError> {
    let composed: ComposedYaml = compose_marks(contents)?;
    let Some(root) = composed.root else {
        return Ok(None);
    };
    let load: Option<(usize, usize)> = match position {
        None => entry(&composed, root, LOAD_KEY),
        Some(index) => entry(&composed, root, LOADS_KEY)
            .and_then(
                |(_, list)| match composed.nodes.get(list).map(|node| &node.content) {
                    Some(ComposedYamlContent::Sequence(items)) => items.get(index).copied(),
                    _ => None,
                },
            )
            .map(|item| (composed.nodes[item].start, item)),
    };
    let Some((start, load)) = load else {
        return Ok(None);
    };
    let found: Option<usize> = deepest(&composed, load, path).or_else(|| {
        position
            .and(entry(&composed, root, LOAD_DEFAULTS_KEY))
            .and_then(|(_, defaults)| deepest(&composed, defaults, path))
    });
    Ok(Some(line_of(contents, found.unwrap_or(start))))
}
