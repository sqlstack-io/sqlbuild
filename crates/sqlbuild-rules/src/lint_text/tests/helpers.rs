use std::path::{Path, PathBuf};

use crate::lint_text::constants::{DIRECTIVE_FIX_REASON, DIRECTIVE_MESSAGE};
use crate::lint_text::errors::LintTextError;
use crate::lint_text::main::format_sql_bodies::format_sql_bodies;
use crate::lint_text::models::{FormatFile, SuppressionFinding};

const INDENT: &str = "\n            ";

/// The rejection finding for a directive on `line`, printing `rest` after the entry header.
pub(crate) fn directive_finding(line: usize, rule: &str, rest: &[&str]) -> SuppressionFinding {
    let mut remediation: String = format!(
        "Remove this comment, then fix the {rule} finding, or record it as a reviewed exception \
         in sqlbuild_project.toml:{INDENT}[[rules.rule_exceptions]]"
    );
    for line in rest {
        remediation.push_str(INDENT);
        remediation.push_str(line);
    }
    SuppressionFinding {
        file: 0,
        line,
        message: DIRECTIVE_MESSAGE.to_owned(),
        remediation,
        fault: true,
        fix: None,
        fix_unavailable_reason: Some(DIRECTIVE_FIX_REASON),
    }
}

/// A macro nesting `depth` calls, each with a comment that keeps it on several lines, `step` per level.
pub(crate) fn nested_macro(depth: usize, step: &str) -> String {
    let mut body: String = String::new();
    for level in 0..depth {
        body.push_str(&format!("{}COALESCE(\n", step.repeat(level)));
    }
    body.push_str(&format!("{}@value_text", step.repeat(depth)));
    for level in (0..depth).rev() {
        let inner: String = step.repeat(level + 1);
        body.push_str(&format!(
            ",\n{inner}-- Level {level}\n{inner}'level {level}'\n{})",
            step.repeat(level)
        ));
    }
    format!("MACRO (arguments (value_text VARCHAR), returns VARCHAR);\n\n{body}\n")
}

/// The project macro file `contents` as one `sqb format` run on `dialect` leaves it, without faults.
pub(crate) fn formatted_macro(contents: &str, dialect: &str) -> Result<String, LintTextError> {
    let files = [FormatFile {
        relative_parts: Some(vec![
            "macros".to_string(),
            "sql".to_string(),
            "m.sql".to_string(),
        ]),
        contents: contents.to_string(),
    }];
    let result = format_sql_bodies(&files, dialect, 100)?;
    assert_eq!(result.faults, Vec::new(), "{dialect}");
    Ok(result
        .formatted
        .into_iter()
        .next()
        .map_or_else(|| contents.to_string(), |(_, text)| text))
}

/// Each SQLBuild project Git tracks under `root`, with the tracked `.sql` files whose innermost project it is.
pub(crate) fn repository_projects(root: &Path) -> Vec<(PathBuf, Vec<FormatFile>)> {
    let listed = std::process::Command::new("git")
        .args(["ls-files", "-z", "*sqlbuild_project.toml", "*.sql"])
        .current_dir(root)
        .output()
        .expect("git runs in the repository");
    assert!(
        listed.status.success(),
        "git lists the repository's files: {}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let paths: Vec<PathBuf> = String::from_utf8_lossy(&listed.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    let projects: Vec<PathBuf> = paths
        .iter()
        .filter(|path| path.ends_with("sqlbuild_project.toml"))
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect();
    projects
        .iter()
        .map(|project| {
            let files: Vec<FormatFile> = paths
                .iter()
                .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
                .filter(|path| {
                    projects
                        .iter()
                        .filter(|candidate| path.starts_with(candidate))
                        .max_by_key(|candidate| candidate.components().count())
                        == Some(project)
                })
                .map(|path| FormatFile {
                    relative_parts: path.strip_prefix(project).ok().map(|relative| {
                        relative
                            .components()
                            .map(|part| part.as_os_str().to_string_lossy().into_owned())
                            .collect()
                    }),
                    contents: std::fs::read_to_string(root.join(path))
                        .expect("a tracked SQL file reads"),
                })
                .collect();
            (root.join(project), files)
        })
        .collect()
}
