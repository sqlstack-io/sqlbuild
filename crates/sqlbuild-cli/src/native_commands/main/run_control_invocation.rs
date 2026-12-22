use crate::native_commands::_helpers::command::store_migration::{apply_migration, migration_url};
use crate::native_commands::_helpers::location::execution::run_control_action;
use dagnet_commands::argv::models::Namespace;
use sqlbuild_orchestration::api::main::openapi_document::openapi_document;
pub(crate) fn run_control_invocation(namespace: &Namespace) -> Option<i32> {
    dagnet_commands::roles::main::run_control_invocation::run_control_invocation(
        namespace,
        openapi_document,
        |runtime| {
            dagnet_commands::roles::main::run_store_migration::run_store_migration(
                namespace,
                runtime,
                || migration_url(namespace),
                apply_migration,
            )
        },
        (
            run_control_action,
            crate::native_commands::_helpers::admin::rows::work_rows,
        ),
    )
}
