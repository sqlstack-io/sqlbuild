use crate::argv::models::Stream;
use crate::roles::constants::{ADMIN_OPEN_NOTICE, OPENING_STORE, STORE_READY};
use crate::terminal::main::write_output::write_output;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Only announce an admin store that opens slowly unless verbose output was requested.
pub async fn open_admin_store(
    opening: impl Future<Output = Result<ControlStore, ControlError>>,
    verbose: bool,
) -> Result<ControlStore, ControlError> {
    tokio::pin!(opening);
    if !verbose {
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
