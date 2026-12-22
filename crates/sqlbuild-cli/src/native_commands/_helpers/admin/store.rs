//! `sqb admin` opens its store quietly, unless asked to say so or opening is slow.

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::control_store::models::ControlPool;

use crate::native_commands::_helpers::command::decision::{
    control_database, control_database_variable,
};
use dagnet_commands::argv::main::flag::flag;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::open_migrated_store;
use crate::native_commands::constants::{ADMIN_OPEN_NOTICE, OPENING_STORE, STORE_READY};
use dagnet_cli::server_config::models::ServerSection;
use dagnet_commands::argv::models::{Namespace, Stream};

/// Open and migrate the store, announcing it with `--verbose` or once it takes noticeably long.
pub(crate) async fn open_admin_store(namespace: &Namespace) -> Result<ControlStore, ControlError> {
    let url: String = control_database(
        namespace,
        &control_database_variable(namespace, &ServerSection::default()),
    )?;
    let opening = open_migrated_store(&url, ControlPool::for_server(None, 0));
    tokio::pin!(opening);
    if !flag(namespace, "verbose") {
        tokio::select! {
            biased;
            opened = &mut opening => return opened,
            () = tokio::time::sleep(ADMIN_OPEN_NOTICE) => {}
        }
    }
    drop(write_output(&[(Stream::Stderr, OPENING_STORE)]));
    let store: ControlStore = opening.await?;
    drop(write_output(&[(Stream::Stderr, STORE_READY)]));
    Ok(store)
}
