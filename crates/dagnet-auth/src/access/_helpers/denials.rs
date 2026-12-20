//! The reason a denial records and the reason it shows, naming the action as the host's vocabulary spells it.

use serde_json::Value;

use crate::access::constants::GRANTED_BY;
use crate::access::types::AccessAction;
use dagnet_store::store::errors::ControlError;

pub(crate) fn action_name(action: impl serde::Serialize) -> Result<String, ControlError> {
    match serde_json::to_value(action) {
        Ok(Value::String(name)) => Ok(name),
        _ => Err(ControlError::Invalid("unnamed permission action".into())),
    }
}

/// The audited reason naming up to twenty missing nodes and node-free text for the caller, each ending with the granting roles.
pub(crate) fn denial_reason<A: AccessAction>(
    action: A,
    missing: &[String],
    roles: &[String],
) -> Result<(String, String), ControlError> {
    let action = action_name(action)?;
    let granted = format!("{GRANTED_BY}{}", roles.join(", "));
    let shown = format!("missing {action} permission for this target{granted}");
    if missing.is_empty() {
        return Ok((
            format!("missing permission in this scope; all requested nodes denied{granted}"),
            shown,
        ));
    }
    let listed: Vec<&str> = missing.iter().take(20).map(String::as_str).collect();
    let more = missing.len() - listed.len();
    let suffix = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    Ok((
        format!(
            "missing {action} on nodes {}{suffix}; all requested nodes denied{granted}",
            listed.join(", ")
        ),
        shown,
    ))
}
