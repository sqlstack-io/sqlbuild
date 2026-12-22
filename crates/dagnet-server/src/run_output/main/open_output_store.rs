//! Open the output store `server.toml` names, or the default folder for the control store.

use std::path::PathBuf;
use std::sync::Arc;

use object_store::ObjectStore;
use object_store::local::LocalFileSystem;
use object_store::path::Path;

use crate::run_output::_helpers::store::objects::{output_failed, s3_objects};
use crate::run_output::constants::{FILE_SCHEME, S3_SCHEME};
use crate::run_output::models::OutputStore;
use dagnet_store::store::errors::ControlError;

pub fn open_output_store(
    mut location: String,
    max_bytes_per_run: Option<u64>,
) -> Result<OutputStore, ControlError> {
    let (objects, prefix): (Arc<dyn ObjectStore>, Path) =
        if let Some(folder) = location.strip_prefix(FILE_SCHEME) {
            std::fs::create_dir_all(folder)?;
            let resolved: PathBuf = std::path::absolute(folder)?;
            location = format!("{FILE_SCHEME}{}", resolved.display());
            (
                Arc::new(LocalFileSystem::new_with_prefix(resolved).map_err(output_failed)?),
                Path::default(),
            )
        } else if let Some(rest) = location.strip_prefix(S3_SCHEME) {
            s3_objects(rest)?
        } else {
            return Err(ControlError::Invalid(format!(
                "[output] store must be a file:// folder or an s3:// bucket, not {location}"
            )));
        };
    Ok(OutputStore {
        objects,
        prefix,
        location,
        max_bytes_per_run,
    })
}
