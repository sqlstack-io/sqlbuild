//! Token and service account commands the control-store owner runs; a new key appears only in the result.

use crate::admin::main::name_or_id::name_or_id;
use dagnet_auth::access::main::{
    service_accounts::create_service_account::create_service_account,
    service_accounts::find_service_account::find_service_account,
    service_accounts::list_service_accounts::list_service_accounts,
    service_accounts::rotate_service_key::rotate_service_key,
    service_accounts::set_service_account_disabled::set_service_account_disabled,
};
use dagnet_auth::access::models::{ServiceAccountAuthority, ServiceKeyRotation};
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::main::tokens::revoke_token::revoke_token;
use dagnet_auth::credentials::main::tokens::rotate_token::rotate_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

use dagnet_auth::access::types::AccessAction;

use crate::admin::models::{AdminDone, ServiceAccountAdmin, TokenAdmin};

/// A location token command, by the control-store owner.
pub(crate) async fn run_token_admin<R>(
    store: &ControlStore,
    context: &AuditContext,
    action: TokenAdmin,
) -> Result<AdminDone<R>, ControlError> {
    let location: String = match &action {
        TokenAdmin::Issue(CredentialScope::Location { location_id }, _) => {
            name_or_id(store, *location_id).await?
        }
        _ => String::new(),
    };
    match action {
        TokenAdmin::Issue(scope, expires_at) => Ok(AdminDone::TokenIssued {
            token: issue_token(store, context, scope, expires_at).await?,
            location,
        }),
        TokenAdmin::Revoke(id) => Ok(AdminDone::TokenRevoked {
            id,
            revoked: revoke_token(store, context, id).await?,
        }),
        TokenAdmin::Rotate(replaced, overlap_minutes) => Ok(AdminDone::TokenRotated {
            replaced,
            token: rotate_token(store, context, (replaced, overlap_minutes)).await?,
        }),
    }
}

/// A service account command, by the control-store owner.
pub(crate) async fn run_service_account_admin<Action: AccessAction, R>(
    prefix: &str,
    store: &ControlStore,
    context: &AuditContext,
    action: ServiceAccountAdmin,
) -> Result<AdminDone<R>, ControlError> {
    let owner = (context, ServiceAccountAuthority::Owner);
    match action {
        ServiceAccountAdmin::Create { request, key } => {
            let issued =
                create_service_account::<Action>(store, owner, (&request, key.as_deref()), prefix)
                    .await?;
            Ok(AdminDone::AccountCreated {
                account: issued.account,
                key: key.is_none().then_some(issued.key.0),
            })
        }
        ServiceAccountAdmin::Rotate {
            name,
            overlap_minutes,
        } => {
            let principal_id = find_service_account(store, &name).await?;
            let rotation = ServiceKeyRotation {
                overlap_minutes: Some(overlap_minutes),
            };
            let issued =
                rotate_service_key::<Action>(store, owner, (principal_id, rotation), prefix)
                    .await?;
            Ok(AdminDone::KeyRotated {
                account: issued.account,
                key: issued.key.0,
            })
        }
        ServiceAccountAdmin::SetDisabled { name, disabled } => {
            let principal_id = find_service_account(store, &name).await?;
            Ok(AdminDone::AccountSwitched {
                account: set_service_account_disabled::<Action>(
                    store,
                    owner,
                    (principal_id, disabled),
                )
                .await?,
                disabled,
            })
        }
        ServiceAccountAdmin::List => Ok(AdminDone::AccountsListed(
            list_service_accounts::<Action>(store, owner).await?,
        )),
    }
}
