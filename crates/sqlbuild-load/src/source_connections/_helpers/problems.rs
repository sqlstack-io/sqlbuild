//! How SQLLoad's problems relate to source connection settings written as templates.

use crate::source_connections::models::TemplatedSetting;

/// Whether `problem` is about the text of a `templated` setting compile didn't know, which waits for the load to connect.
pub(crate) fn waits(problem: &str, templated: &[TemplatedSetting]) -> bool {
    templated
        .iter()
        .any(|setting| quotes_unknown(problem, setting))
}

/// Whether `problem` is about the text of `setting`, unknown at compile: it quotes the template, or is the one problem SQLLoad reports without quoting it, that the text is not a URL.
fn quotes_unknown(problem: &str, setting: &TemplatedSetting) -> bool {
    let Some(rest) = problem.strip_prefix(&format!("[connections.{}]", setting.connection)) else {
        return false;
    };
    !setting.resolved
        && (rest.contains(&setting.template)
            || rest.contains(&format!("{:?}", setting.template))
            || rest.starts_with(&format!(": {} is not a URL", setting.key)))
}

/// `problem`, naming the template of the known `templated` setting it starts with.
pub(crate) fn explained(problem: String, templated: &[TemplatedSetting]) -> String {
    let Some(setting) = templated.iter().find(|setting| {
        setting.resolved
            && problem
                .strip_prefix(&format!(
                    "[connections.{}] {}",
                    setting.connection, setting.key
                ))
                .is_some_and(|rest| rest.starts_with([' ', '.']))
    }) else {
        return problem;
    };
    format!("{problem} (read from {})", setting.template)
}
