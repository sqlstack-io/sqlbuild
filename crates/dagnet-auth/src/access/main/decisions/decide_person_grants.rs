//! Decide scopes for a person without recording anything, for callers that audit each decision themselves.

use uuid::Uuid;

use crate::access::main::decisions::_refusal::refusal;
use crate::access::main::decisions::decide_grant::decide_grant;
use crate::access::main::decisions::person_role_rows::person_role_rows;
use crate::access::models::GrantDecision;
use crate::access::models::PermissionScope;
use crate::access::types::{AccessAction, AmbientGrant};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each scope's granting role, or its audited and shown refusal; `None` overall for an inactive person.
pub async fn decide_person_grants<A: AccessAction, D: AmbientGrant<A> + Copy>(
    transaction: ControlTransaction,
    (principal_id, default_role): (Uuid, D),
    (target, scopes): (&str, &[PermissionScope<A>]),
) -> Result<
    (
        ControlTransaction,
        Option<Vec<Result<String, (String, String)>>>,
    ),
    ControlError,
> {
    let (mut transaction, rows) =
        person_role_rows(transaction, principal_id, Some(target.into())).await?;
    let Some(rows) = rows else {
        return Ok((transaction, None));
    };
    let mut grants: Vec<Result<String, (String, String)>> = Vec::with_capacity(scopes.len());
    for scope in scopes {
        grants.push(match decide_grant(&rows, scope, default_role) {
            GrantDecision::Granted(role) => Ok(role),
            GrantDecision::Denied(missing) => {
                let reasons;
                (transaction, reasons) =
                    refusal(transaction, (&rows, default_role), scope, &missing).await?;
                Err(reasons)
            }
        });
    }
    Ok((transaction, Some(grants)))
}
