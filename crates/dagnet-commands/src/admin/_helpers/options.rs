use crate::admin::constants::{
    ENABLE_CHANGE, RESET_DEFAULT_CHANGE, SET_CURSOR_CHANGE, SKIP_EVENT_CHANGE,
};
use crate::admin::models::ServiceAccountAdmin;
use crate::argv::main::flag::flag;
use crate::argv::main::text::text;
use crate::argv::models::{Namespace, Value};
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::NewServiceAccount;
use dagnet_server::scheduler::models::TriggerChange;
use dagnet_store::store::errors::ControlError;
use serde_json::json;
/// The `--reason` an admin command gives, refused when blank.
pub(crate) fn admin_reason(namespace: &Namespace) -> Result<String, ControlError> {
    let reason = text(namespace, "admin_reason").unwrap_or_default();
    if reason.trim().is_empty() {
        return Err(ControlError::Invalid("--reason must not be blank".into()));
    }
    Ok(reason)
}

/// The service account command `action` names, or none for the other admin commands.
pub(crate) fn service_account_admin(
    namespace: &Namespace,
    action: Option<&str>,
    name: &str,
) -> Result<Option<ServiceAccountAdmin>, ControlError> {
    let named = || {
        if name.trim().is_empty() {
            Err(ControlError::Invalid(
                "service account name is required".into(),
            ))
        } else {
            Ok(name.trim().to_owned())
        }
    };
    let admin = match action {
        Some("create-service-account") => ServiceAccountAdmin::Create {
            request: NewServiceAccount {
                name: named()?,
                description: text(namespace, "admin_description"),
                role: service_role(namespace)?,
            },
            key: imported_key(namespace)?,
        },
        Some("rotate-service-account") => ServiceAccountAdmin::Rotate {
            name: named()?,
            overlap_minutes: overlap_minutes(namespace)?,
        },
        Some("disable-service-account") => ServiceAccountAdmin::SetDisabled {
            name: named()?,
            disabled: true,
        },
        Some("enable-service-account") => ServiceAccountAdmin::SetDisabled {
            name: named()?,
            disabled: false,
        },
        Some("list-service-accounts") => ServiceAccountAdmin::List,
        _ => return Ok(None),
    };
    Ok(Some(admin))
}

/// `--overlap-minutes`, the minutes a rotated credential keeps working; 0 without it.
pub(crate) fn overlap_minutes(namespace: &Namespace) -> Result<i64, ControlError> {
    match namespace.get("admin_overlap_minutes") {
        Some(Value::Int(minutes)) => minutes
            .parse::<i64>()
            .map_err(|_| ControlError::Invalid("--overlap-minutes must be a whole number".into())),
        _ => Ok(0),
    }
}

/// The built-in role `--role` names.
fn service_role(namespace: &Namespace) -> Result<BuiltinRole, ControlError> {
    serde_json::from_value(json!(text(namespace, "admin_role").unwrap_or_default()))
        .map_err(|_| ControlError::Invalid("--role is viewer, operator, developer or admin".into()))
}

/// The key held in the variable `--key-from-env` names, when it names one.
fn imported_key(namespace: &Namespace) -> Result<Option<String>, ControlError> {
    let Some(variable) = text(namespace, "admin_key_env") else {
        return Ok(None);
    };
    match std::env::var(&variable) {
        Ok(key) if !key.is_empty() => Ok(Some(key)),
        Ok(_) | Err(std::env::VarError::NotPresent) => Err(ControlError::Invalid(format!(
            "--key-from-env names {variable}, which is not set"
        ))),
        Err(std::env::VarError::NotUnicode(_)) => Err(ControlError::Invalid(format!(
            "--key-from-env names {variable}, which doesn't hold UTF-8 text"
        ))),
    }
}

pub(crate) fn trigger_change(namespace: &Namespace) -> Result<TriggerChange, ControlError> {
    let kind = text(namespace, "admin_trigger_change")
        .unwrap_or_default()
        .replace('-', "_");
    let mut change = json!({ "kind": kind });
    let cursor = text(namespace, "admin_cursor");
    if let Some(cursor) = &cursor {
        if kind != SET_CURSOR_CHANGE {
            return Err(ControlError::Invalid(
                "--cursor is only valid for set-cursor".into(),
            ));
        }
        change["time"] = json!(cursor);
    }
    let event = text(namespace, "admin_sensor_event");
    if let Some(event) = &event {
        if kind != SKIP_EVENT_CHANGE {
            return Err(ControlError::Invalid(
                "--event is only valid for skip-event".into(),
            ));
        }
        change["event"] = json!(event);
    }
    let resume = match (
        flag(namespace, "admin_catch_up"),
        flag(namespace, "admin_skip"),
    ) {
        (true, true) => {
            return Err(ControlError::Invalid(
                "choose one of --catch-up and --skip".into(),
            ));
        }
        (true, false) => Some("catch_up"),
        (false, true) => Some("skip"),
        (false, false) => None,
    };
    if let Some(resume) = resume {
        if kind != ENABLE_CHANGE && kind != RESET_DEFAULT_CHANGE {
            return Err(ControlError::Invalid(
                "--catch-up and --skip are only valid for enable and reset-default".into(),
            ));
        }
        change["resume"] = json!(resume);
    }
    let change: TriggerChange = serde_json::from_value(change)
        .map_err(|error| ControlError::Invalid(format!("trigger change: {error}")))?;
    Ok(change)
}
