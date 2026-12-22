use crate::argv::models::Stream;
use crate::location::constants::CHANGED_PATHS_SHOWN;
use crate::terminal::main::write_output::write_output;
use dagnet_server::dev_events::main::dev_event_line::dev_event_line;
use dagnet_server::dev_events::models::DevEvent;
use std::collections::BTreeMap;
/// Tell `dev` which inputs changed since the last compile: the first few paths and how many more.
pub fn report_changed_inputs<T: PartialEq>(before: &[T], after: &[T], path: fn(&T) -> &str) {
    let before: BTreeMap<&str, &T> = before.iter().map(|stamp| (path(stamp), stamp)).collect();
    let after: BTreeMap<&str, &T> = after.iter().map(|stamp| (path(stamp), stamp)).collect();
    let changed: Vec<&str> = after
        .iter()
        .filter(|(path, stamp)| before.get(*path) != Some(*stamp))
        .map(|(path, _)| *path)
        .chain(
            before
                .keys()
                .copied()
                .filter(|path| !after.contains_key(path)),
        )
        .collect();
    if changed.is_empty() {
        return;
    }
    let shown: usize = changed.len().min(CHANGED_PATHS_SHOWN);
    drop(write_output(&[(
        Stream::Stdout,
        &dev_event_line(&DevEvent::Changed {
            paths: changed[..shown]
                .iter()
                .map(|path| (*path).to_owned())
                .collect(),
            more: changed.len() - shown,
        }),
    )]));
}
