//! Chunks in the output store, keyed by run, claim and batch.

use std::sync::Arc;

use object_store::aws::AmazonS3Builder;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use uuid::Uuid;

use crate::run_output::_helpers::store::chunks::decompress;
use crate::run_output::models::OutputStore;
use dagnet_api::tls::main::install_crypto_provider::install_crypto_provider;
use dagnet_store::store::errors::ControlError;

/// The key of one batch's chunk; a retried batch writes the same object again.
pub(crate) fn chunk_key(store: &OutputStore, (run_id, claim_id): (Uuid, Uuid), batch: u64) -> Path {
    run_prefix(store, run_id)
        .join(claim_id.to_string())
        .join(format!("{batch:012}.zst"))
}

/// Every object of one run sits under this prefix.
pub(crate) fn run_prefix(store: &OutputStore, run_id: Uuid) -> Path {
    store.prefix.clone().join("runs").join(run_id.to_string())
}

pub(crate) async fn put_chunk(
    store: &OutputStore,
    key: &Path,
    stored: Vec<u8>,
) -> Result<(), ControlError> {
    store
        .objects
        .put(key, stored.into())
        .await
        .map_err(output_failed)?;
    Ok(())
}

/// A chunk's text, at most `capacity` bytes.
pub(crate) async fn read_chunk(
    store: &OutputStore,
    key: &str,
    capacity: usize,
) -> Result<String, ControlError> {
    let stored = store
        .objects
        .get(&Path::from(key))
        .await
        .map_err(output_failed)?
        .bytes()
        .await
        .map_err(output_failed)?;
    let text: String = tokio::task::spawn_blocking(move || decompress(&stored, capacity)).await??;
    Ok(text)
}

/// Delete chunks; one already gone is not an error.
pub(crate) async fn delete_chunks(
    store: &OutputStore,
    keys: &[String],
) -> Result<(), ControlError> {
    for key in keys {
        match store.objects.delete(&Path::from(key.as_str())).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => {}
            Err(error) => return Err(output_failed(error)),
        }
    }
    Ok(())
}

/// The control-plane error for a failure of the run output object store.
pub(crate) fn output_failed(error: object_store::Error) -> ControlError {
    ControlError::OutputStore(error.to_string())
}

/// The S3 bucket and key prefix `rest` names, after `s3://`, with credentials from the standard AWS environment or role.
pub(crate) fn s3_objects(rest: &str) -> Result<(Arc<dyn ObjectStore>, Path), ControlError> {
    install_crypto_provider();
    let (bucket, prefix) = rest.split_once('/').unwrap_or((rest, ""));
    if bucket.is_empty() {
        return Err(ControlError::Invalid(
            "[output] store needs a bucket, as in s3://bucket/prefix".into(),
        ));
    }
    let objects = AmazonS3Builder::from_env()
        .with_bucket_name(bucket)
        .build()
        .map_err(output_failed)?;
    Ok((Arc::new(objects), Path::from(prefix.trim_matches('/'))))
}
