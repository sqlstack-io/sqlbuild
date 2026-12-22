//! The runtime section of `debug`.

use crate::debug_report::models::{DebugLine, DebugRuntime};

/// The host version, interpreter and platform lines.
#[must_use]
pub fn debug_runtime_lines(runtime: &DebugRuntime, version_label: &str) -> Vec<DebugLine> {
    vec![
        DebugLine::plain(
            version_label,
            runtime.version.as_deref().unwrap_or("unknown"),
        ),
        DebugLine::plain("python version", &runtime.python_version),
        DebugLine::plain("python path", &runtime.python_path),
        DebugLine::plain("os info", &runtime.os_info),
    ]
}
