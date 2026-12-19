//! Decide scopes for a person without recording anything, for dry runs that must not audit while people type.

use uuid::Uuid;

use crate::authorization::main::decisions::decide_person_grants::decide_person_grants;
use crate::authorization::models::DefaultRole;
use crate::authorization::types::PermissionScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each scope's refusal as a launch would show it, `None` where granted; `None` overall for an inactive person.
pub(crate) async fn decide_person_scopes(
    transaction: ControlTransaction,
    principal_id: Uuid,
    scopes: (&str, &[PermissionScope]),
) -> Result<(ControlTransaction, Option<Vec<Option<String>>>), ControlError> {
    let (transaction, grants) =
        decide_person_grants(transaction, (principal_id, DefaultRole::None), scopes).await?;
    let Some(grants) = grants else {
        return Ok((transaction, None));
    };
    let mut refusals: Vec<Option<String>> = Vec::with_capacity(grants.len());
    for grant in grants {
        refusals.push(match grant {
            Ok(_) => None,
            Err((_, shown)) => Some(shown),
        });
    }
    Ok((transaction, Some(refusals)))
}
