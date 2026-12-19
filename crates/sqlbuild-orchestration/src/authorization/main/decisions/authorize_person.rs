//! Live identity and the union of assigned and group role grants decide every node under lock.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::decisions::deny_authorization::deny;
use crate::authorization::models::DefaultRole;
use crate::authorization::types::PermissionScope;
use dagnet_auth::access::main::decide_grant::decide_grant;
use dagnet_auth::access::main::denial_reason::denial_reason;
use dagnet_auth::access::main::person_role_rows::person_role_rows;
use dagnet_auth::access::models::GrantDecision;
use dagnet_auth::credentials::constants::ANONYMOUS_PRINCIPAL;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn authorize_person(
    transaction: ControlTransaction,
    (context, principal_id): (&AuditContext, Uuid),
    scope: &PermissionScope,
    default_role: DefaultRole,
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
            let (audited, shown) = denial_reason(scope.action, &missing)?;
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
