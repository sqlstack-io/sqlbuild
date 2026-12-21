use crate::launcher::_helpers::digest::{os_bytes, process, programs, update};
use crate::launcher::models::LaunchContext;
use std::ffi::OsString;
use std::path::Path;

/// The digest of the program, its Python handoff, arguments, directory, environment and terminals.
#[must_use]
pub fn launch_digest(
    context: &LaunchContext<'_>,
    environment: Vec<(OsString, OsString)>,
    arguments: &[OsString],
    cwd: &Path,
) -> String {
    let mut hasher = programs(context);
    update(&mut hasher, &(arguments.len() as u64).to_le_bytes());
    for argument in arguments {
        update(&mut hasher, &os_bytes(argument));
    }
    update(&mut hasher, &os_bytes(cwd.as_os_str()));
    process(hasher, environment)
}
