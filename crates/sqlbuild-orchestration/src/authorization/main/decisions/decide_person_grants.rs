//! Decide scopes for a person without recording anything, for callers that audit each decision themselves.

use uuid::Uuid;

use crate::authorization::models::DefaultRole;
use crate::authorization::types::PermissionScope;
use dagnet_auth::access::main::decide_grant::decide_grant;
use dagnet_auth::access::main::denial_reason::denial_reason;
use dagnet_auth::access::main::person_role_rows::person_role_rows;
use dagnet_auth::access::models::GrantDecision;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each scope's granting role, or its audited and shown refusal; `None` overall for an inactive person.
pub(crate) async fn decide_person_grants(
    transaction: ControlTransaction,
    (principal_id, default_role): (Uuid, DefaultRole),
    (target, scopes): (&str, &[PermissionScope]),
) -> Result<
    (
        ControlTransaction,
        Option<Vec<Result<String, (String, String)>>>,
    ),
    ControlError,
> {
    let (transaction, rows) =
        person_role_rows(transaction, principal_id, Some(target.into())).await?;
    let Some(rows) = rows else {
        return Ok((transaction, None));
    };
    let mut grants: Vec<Result<String, (String, String)>> = Vec::with_capacity(scopes.len());
    for scope in scopes {
        grants.push(match decide_grant(&rows, scope, default_role) {
            GrantDecision::Granted(role) => Ok(role),
            GrantDecision::Denied(missing) => Err(denial_reason(scope.action, &missing)?),
        });
    }
    Ok((transaction, Some(grants)))
}
