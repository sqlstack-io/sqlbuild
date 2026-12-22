use crate::admin::_helpers::options::service_account_admin;
use crate::admin::_helpers::requests::control_request;
use crate::admin::models::ControlAdmin;
use crate::argv::main::text::text;
use crate::argv::models::Namespace;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;
pub fn control_admin<J, W>(
    namespace: &Namespace,
    job: impl FnOnce(
        &Namespace,
        (Uuid, Uuid),
        (String, String),
        (String, i64),
    ) -> Result<J, ControlError>,
    check: impl FnOnce((Uuid, Uuid), String, String) -> W,
) -> Result<ControlAdmin<J, W>, ControlError> {
    let value = text(namespace, "admin_subject").unwrap_or_default();
    let action = text(namespace, "admin_command");
    if action.as_deref() == Some("create-user") {
        if value.trim().is_empty() {
            return Err(ControlError::Invalid("user name is required".into()));
        }
        return Ok(ControlAdmin::BootstrapUser(value));
    }
    if action.as_deref() == Some("create-location") {
        if value.trim().is_empty() {
            return Err(ControlError::Invalid("location name is required".into()));
        }
        return Ok(ControlAdmin::CreateLocation(value));
    }
    if let Some(service) = service_account_admin(namespace, action.as_deref(), &value)? {
        return Ok(ControlAdmin::ServiceAccount(service));
    }
    if action.as_deref() == Some("create-principal") {
        if value.trim().is_empty() {
            return Err(ControlError::Invalid("principal name is required".into()));
        }
        return Ok(ControlAdmin::CreatePrincipal(value));
    }
    let id = Uuid::parse_str(&value)
        .map_err(|_| ControlError::Invalid("a valid subject UUID is required".into()))?;
    if let Some(command) =
        crate::admin::_helpers::credentials::credential(namespace, action.as_deref(), id)?
    {
        return Ok(command);
    }
    control_request(namespace, (action.as_deref(), id), job, check)
}
