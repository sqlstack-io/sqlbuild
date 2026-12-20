//! Live identity and the union of assigned and group role grants decide every node under lock.

use serde_json::json;
use uuid::Uuid;

use crate::access::main::decisions::_refusal::refusal;
use crate::access::main::decisions::decide_grant::decide_grant;
use crate::access::main::decisions::deny_authorization::deny;
use crate::access::main::decisions::person_role_rows::person_role_rows;
use crate::access::models::GrantDecision;
use crate::access::models::PermissionScope;
use crate::access::types::{AccessAction, AmbientGrant};
use crate::credentials::constants::ANONYMOUS_PRINCIPAL;
use crate::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub async fn authorize_person<A: AccessAction>(
    transaction: ControlTransaction,
    (context, principal_id): (&AuditContext, Uuid),
    scope: &PermissionScope<A>,
    default_role: impl AmbientGrant<A> + Copy,
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    if let Some(writer) = transaction.writer() {
        writer.principal.get_or_init(|| principal_id);
    }
    let mut context = AuditContext {
        actor: if principal_id == ANONYMOUS_PRINCIPAL {
            context.actor.clone()
        } else {
            format!("principal:{principal_id}")
        },
        granting_role: "none".into(),
        ..context.clone()
    };
    let (transaction, rows) =
        person_role_rows(transaction, principal_id, scope.target.clone()).await?;
    let Some(rows) = rows else {
        return deny(
            transaction,
            &context,
            json!(scope),
            "authenticated active person required",
        )
        .await;
    };
    match decide_grant(&rows, scope, default_role) {
        GrantDecision::Granted(role) => {
            context.granting_role = role;
            Ok((transaction, context))
        }
        GrantDecision::Denied(missing) => {
            let (transaction, (audited, shown)) =
                refusal(transaction, (&rows, default_role), scope, &missing).await?;
            deny(transaction, &context, json!(scope), &audited)
                .await
                .map_err(|error| match error {
                    ControlError::Denied { decision_id, .. } => ControlError::Denied {
                        reason: shown,
                        decision_id,
                    },
                    error => error,
                })
        }
    }
}
