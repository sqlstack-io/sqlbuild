use crate::admin::_helpers::options::overlap_minutes;
use crate::admin::models::{ControlAdmin, TokenAdmin};
use crate::argv::main::text::text;
use crate::argv::models::Namespace;
use crate::terminal::main::read_password::read_password;
use chrono::{DateTime, Utc};
use dagnet_auth::credentials::models::CredentialScope;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;
pub(crate) fn credential<J, W>(
    namespace: &Namespace,
    action: Option<&str>,
    id: Uuid,
) -> Result<Option<ControlAdmin<J, W>>, ControlError> {
    Ok(Some(match action {
        Some("issue-location-token") => {
            let expiry = DateTime::parse_from_rfc3339(
                &text(namespace, "admin_expires_at").unwrap_or_default(),
            )
            .map_err(|_| ControlError::Invalid("--expires-at must be an RFC3339 timestamp".into()))?
            .with_timezone(&Utc);
            if expiry <= Utc::now() {
                return Err(ControlError::Invalid(
                    "token expiry must be in the future".into(),
                ));
            }
            ControlAdmin::Token(TokenAdmin::Issue(
                CredentialScope::Location { location_id: id },
                expiry,
            ))
        }
        Some("revoke-token") => ControlAdmin::Token(TokenAdmin::Revoke(id)),
        Some("rotate-token") => {
            ControlAdmin::Token(TokenAdmin::Rotate(id, overlap_minutes(namespace)?))
        }
        Some("set-password") => ControlAdmin::SetPassword(id, read_password()?),
        Some("grant-admin") => ControlAdmin::GrantAdmin(id),
        _ => return Ok(None),
    }))
}
