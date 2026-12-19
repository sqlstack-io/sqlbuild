//! A refusal's reason, with why its permission is needed.

use crate::authorization::_helpers::custom_roles::GRANTED_BY;

/// A refusal with `detail` saying why its permission is needed, ahead of the roles that grant it.
pub(crate) fn with_denial_detail(reason: &str, detail: &str) -> String {
    match reason.split_once(GRANTED_BY) {
        Some((missing, roles)) => format!("{missing}: {detail}{GRANTED_BY}{roles}"),
        None => format!("{reason}: {detail}"),
    }
}
