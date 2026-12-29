//! Development uses the ordinary local launcher without writing derived launcher configuration.

use std::path::PathBuf;

use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

use crate::snapshot_files::constants::DEFAULT_SNAPSHOT_FILES_DAYS;
use crate::snapshot_files::types::Workers;
use dagnet_server::sandbox_workers::models::{SandboxWorkers, LocalSandboxWorker};

pub(crate) fn open_development_workers(
    (location_id, target): (Uuid, String),
    project_dir: PathBuf,
    executable: PathBuf,
    (server_url, written): (String, Vec<(&'static str, PathBuf)>),
) -> Result<Workers, ControlError> {
    Ok(Workers::new(
        SandboxWorkers {
            local: vec![LocalSandboxWorker {
                location: String::new(),
                location_id,
                target,
                server_url,
                max_workers: std::thread::available_parallelism()?,
                project_dir,
                executable,
                pool_caps: Default::default(),
                written,
            }],
            docker: Vec::new(),
        },
        "SQLBUILD_CONTROL_DATABASE_URL".into(),
        (
            DEFAULT_SNAPSHOT_FILES_DAYS,
            sqlbuild_orchestration::worker::constants::DEFAULT_MAX_CANCEL_GRACE,
        ),
    ))
}
