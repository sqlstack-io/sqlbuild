//! The local database file each snapshot's target writes, for the adapters that open one from a single process.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::snapshots::constants::{CONNECTION_DOCUMENT, FILE_DATABASE_KEYS};
use crate::snapshots::models::ConnectionDetails;
use dagnet_server::snapshots::main::read_snapshots_documents::read_snapshots_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each snapshot's DuckDB or SQLite file, as its location published it; a snapshot without a connection document, or whose database is in memory or remote, has none.
pub(crate) async fn snapshot_database_files(
    transaction: ControlTransaction,
    snapshot_ids: &BTreeSet<Uuid>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, String>), ControlError> {
    let (transaction, documents) =
        read_snapshots_documents(transaction, snapshot_ids, Some(&[CONNECTION_DOCUMENT])).await?;
    let mut files: BTreeMap<Uuid, String> = BTreeMap::new();
    for (snapshot_id, kinds) in documents {
        let Some(document) = kinds.get(CONNECTION_DOCUMENT) else {
            continue;
        };
        let details: ConnectionDetails = serde_json::from_value(document.clone())
            .map_err(|error| ControlError::Schema(format!("connection document: {error}")))?;
        if let Some(file) = database_file(&details) {
            files.insert(snapshot_id, file);
        }
    }
    Ok((transaction, files))
}

/// The file a file-database connection names when it is a path on the location's disk: in-memory databases, `md:` and URLs are not absolute paths on any platform.
fn database_file(details: &ConnectionDetails) -> Option<String> {
    if !FILE_DATABASE_KEYS
        .iter()
        .any(|(adapter, _)| *adapter == details.adapter)
    {
        return None;
    }
    let host: &str = details.host.as_deref()?;
    let windows_drive: bool = matches!(
        host.as_bytes(),
        [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic()
    );
    (host.starts_with('/') || host.starts_with("\\\\") || windows_drive).then(|| host.to_owned())
}
