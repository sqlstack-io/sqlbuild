use crate::launcher::constants::{MISSING_FILE_STAMP, VOLATILE_ENVIRONMENT};
use crate::launcher::models::LaunchContext;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[cfg(unix)]
pub(crate) fn os_bytes(value: &std::ffi::OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    value.as_bytes().to_vec()
}

#[cfg(not(unix))]
pub(crate) fn os_bytes(value: &std::ffi::OsStr) -> Vec<u8> {
    value.to_string_lossy().into_owned().into_bytes()
}

pub(crate) fn update(hasher: &mut blake3::Hasher, field: &[u8]) {
    let _ = hasher.update(&(field.len() as u64).to_le_bytes());
    let _ = hasher.update(field);
}

fn file_stamp(path: &Path) -> Vec<u8> {
    let Ok(metadata) = std::fs::metadata(path) else {
        return MISSING_FILE_STAMP.to_vec();
    };
    let modified: u128 = match metadata
        .modified()
        .map(|time| time.duration_since(UNIX_EPOCH))
    {
        Ok(Ok(elapsed)) => elapsed.as_nanos(),
        _ => 0,
    };
    format!("{}:{modified}", metadata.len()).into_bytes()
}

fn is_volatile(name: &std::ffi::OsStr) -> bool {
    VOLATILE_ENVIRONMENT
        .iter()
        .any(|volatile| name == *volatile)
}

pub(crate) fn programs(context: &LaunchContext<'_>) -> blake3::Hasher {
    let mut hasher = blake3::Hasher::new();
    update(&mut hasher, context.domain.as_bytes());
    update(&mut hasher, context.version.as_bytes());
    for path in [context.program, context.python_cli] {
        update(&mut hasher, &os_bytes(path.as_os_str()));
        update(&mut hasher, &file_stamp(path));
    }
    if let Ok(script) = std::fs::read(context.python_cli) {
        update(&mut hasher, &script);
    }
    hasher
}

pub(crate) fn process(
    mut hasher: blake3::Hasher,
    mut environment: Vec<(OsString, OsString)>,
) -> String {
    environment.retain(|(name, _)| !is_volatile(name));
    environment.sort();
    for (name, value) in &environment {
        update(&mut hasher, &os_bytes(name));
        update(&mut hasher, &os_bytes(value));
    }
    let terminals = [
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
        std::io::stderr().is_terminal(),
    ];
    update(&mut hasher, &terminals.map(u8::from));
    hasher.finalize().to_hex().to_string()
}
