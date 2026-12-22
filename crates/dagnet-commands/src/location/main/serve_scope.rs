use crate::argv::main::text::text;
use crate::argv::models::{Namespace, Value};
use dagnet_store::store::errors::ControlError;
pub fn serve_scope(
    namespace: &Namespace,
) -> Result<(std::path::PathBuf, uuid::Uuid, String), ControlError> {
    if namespace
        .get("location_generation")
        .is_some_and(|value| *value != Value::None)
    {
        return Err(ControlError::Invalid(
            "serve derives --generation from the server; do not supply it".into(),
        ));
    }
    let project_dir = text(namespace, "project_dir")
        .map_or_else(std::env::current_dir, |directory| {
            std::fs::canonicalize(directory)
        })?;
    if !project_dir.is_dir() {
        return Err(ControlError::Invalid("project directory must exist".into()));
    }
    let location_id = text(namespace, "location_id")
        .unwrap_or_default()
        .parse()
        .map_err(|_| ControlError::Invalid("location ID must be a UUID".into()))?;
    let target = text(namespace, "target").unwrap_or_default();
    if target.trim().is_empty() {
        return Err(ControlError::Invalid("target must not be blank".into()));
    }
    Ok((project_dir, location_id, target))
}
