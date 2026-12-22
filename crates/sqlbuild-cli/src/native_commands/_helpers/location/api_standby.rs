use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::control_store::models::ControlPool;

use crate::native_commands::_helpers::command::decision::{
    control_database, control_database_variable,
};
use crate::native_commands::_helpers::location::execution::{
    following_url_file, open_migrated_store,
};
use dagnet_cli::server_config::models::ServerSection;
use dagnet_commands::argv::models::Namespace;
use dagnet_store::store::models::ControlStore;
/// Open and migrate the server's store with a pool of `pool`, retrying while the database can't be reached and recording why in `health`.
pub(crate) async fn open_store_waiting(
    namespace: &Namespace,
    server: &ServerSection,
    (health, pool): (&ServerHealth, ControlPool),
) -> Result<ControlStore, ControlError> {
    let variable = control_database_variable(namespace, server);
    let url = control_database(namespace, &variable)?;
    let store = dagnet_commands::roles::main::open_store_waiting::open_store_waiting(
        health,
        &url,
        pool.connections,
        async || open_migrated_store(&url, pool).await,
    )
    .await?;
    Ok(following_url_file(store, (&variable, &url)))
}
