use crate::debug_report::_helpers::env_file_line::env_file_line;
use crate::debug_report::constants::NOT_PRESENT;
use crate::debug_report::models::{DebugLine, EnvFileMarker};
pub fn project_lines(
    (project_file, local_file): (&str, Option<&str>),
    env_file: Option<&EnvFileMarker>,
    project_name: &str,
) -> Vec<DebugLine> {
    let mut lines: Vec<DebugLine> = vec![
        DebugLine::resolved("project file", project_file, "found and valid"),
        DebugLine::resolved(
            "local config",
            local_file.unwrap_or(NOT_PRESENT),
            if local_file.is_some() {
                "found"
            } else {
                NOT_PRESENT
            },
        ),
    ];
    lines.extend(env_file.map(env_file_line));
    lines.push(DebugLine::resolved("project", project_name, "loaded"));
    lines
}
