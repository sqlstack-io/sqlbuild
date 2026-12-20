//! The newest mirrored build of each queried destination.

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::fingerprint_reads;
use crate::warehouse_metadata::models::{FingerprintObservation, FingerprintQuery};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The newest mirrored build of each queried destination, with its definition texts.
#[inline]
pub(crate) async fn latest_fingerprints(
    transaction: ControlTransaction,
    scope: (Uuid, &str, &[FingerprintQuery]),
) -> Result<
    (
        ControlTransaction,
        Vec<Option<(FingerprintObservation, String, String)>>,
    ),
    ControlError,
> {
    fingerprint_reads::latest_fingerprints(transaction, scope).await
}
