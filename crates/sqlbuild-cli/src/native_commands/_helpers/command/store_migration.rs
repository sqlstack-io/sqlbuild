use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::control_store::main::open_store::open_store;
use sqlbuild_orchestration::store_migrations::main::apply_store_migrations::apply_store_migrations;
use sqlbuild_orchestration::store_migrations::main::plan_store_migration::plan_store_migration;

use crate::native_commands::_helpers::command::decision::{
    control_database, control_database_variable,
};
use dagnet_commands::argv::models::Namespace;
use dagnet_commands::server_config::main::read_publication_config::read_publication_config;
use dagnet_store::migrations::models::StorePlan;
pub(crate) fn migration_url(namespace: &Namespace) -> Result<String, ControlError> {
    let config = read_publication_config(namespace)?;
    let url = control_database(
        namespace,
        &control_database_variable(namespace, &config.server),
    )?;
    Ok(url)
}
pub(crate) async fn apply_migration(url: &str, dry_run: bool) -> Result<StorePlan, ControlError> {
    let store = open_store(url).await?;
    let plan = plan_store_migration(&store).await?;
    if !dry_run {
        apply_store_migrations(&store).await?;
    }
    Ok(plan)
}
