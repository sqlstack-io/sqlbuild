use crate::debug_report::models::DebugProvider;
pub(super) fn provider(name: &str, secrets: &[(&str, bool)]) -> DebugProvider {
    DebugProvider {
        name: name.to_owned(),
        relative_path: format!("python/providers/{name}/provider.py"),
        class_name: "Provider".to_owned(),
        secrets: secrets
            .iter()
            .map(|(variable, set)| ((*variable).to_owned(), *set))
            .collect(),
        from_env_file: Vec::new(),
    }
}
