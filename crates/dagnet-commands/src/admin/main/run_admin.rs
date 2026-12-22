use crate::admin::_helpers::accounts::{run_service_account_admin, run_token_admin};
use crate::admin::_helpers::people::{provide_password, restore_admin};
use crate::admin::models::ControlRequest;
use crate::admin::models::{AdminDone, ControlAdmin};
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::types::AccessAction;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::main::locations::create_location::create_location;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
pub async fn run_admin<A: AccessAction, J, W, R>(
    store: &ControlStore,
    prefix: &str,
    action: ControlAdmin<J, W>,
    host: impl AsyncFnOnce(
        &ControlStore,
        &AuditContext,
        ControlRequest<J, W>,
    ) -> Result<AdminDone<R>, ControlError>,
) -> Result<AdminDone<R>, ControlError> {
    let context = AuditContext {
        actor: "local-control-store-owner".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    let context = &context;
    match action {
        ControlAdmin::BootstrapUser(name) => Ok(AdminDone::Bootstrapped {
            id: bootstrap_user(store, context, &name).await?,
            name,
        }),
        ControlAdmin::CreateLocation(name) => Ok(AdminDone::LocationCreated {
            id: create_location(store, &name, context).await?,
            name,
        }),
        ControlAdmin::CreatePrincipal(name) => Ok(AdminDone::PrincipalCreated {
            id: create_principal(store, context, &name).await?,
            name,
        }),
        ControlAdmin::Token(action) => run_token_admin(store, context, action).await,
        ControlAdmin::SetPassword(id, password) => {
            provide_password(store, context, (id, password)).await
        }
        ControlAdmin::GrantAdmin(id) => restore_admin(store, context, id).await,
        ControlAdmin::ServiceAccount(action) => {
            run_service_account_admin::<A, R>(prefix, store, context, action).await
        }
        ControlAdmin::Request(request) => host(store, context, request).await,
    }
}
