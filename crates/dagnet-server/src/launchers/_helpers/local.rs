use crate::launchers::models::{LocalLauncher, LocalSpawn};
use dagnet_process::ownership::main::{prepare_worker::prepare_worker, start_worker::start_worker};
use dagnet_store::store::errors::ControlError;
use std::process::Stdio;
use tokio::process::Command;
impl LocalSpawn {
    pub fn prepare(
        mut command: std::process::Command,
        claim: &dagnet_process::ownership::models::Claim<'_>,
    ) -> Result<Self, ControlError> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let (command, ownership) = prepare_worker(command, claim)?;
        let mut command = Command::from(command);
        command.kill_on_drop(true);
        Ok(LocalSpawn { command, ownership })
    }
}
impl LocalLauncher {
    pub fn claim<'a>(
        &'a self,
        claim_id: uuid::Uuid,
        names: dagnet_process::ownership::models::WorkerNames,
    ) -> dagnet_process::ownership::models::Claim<'a> {
        dagnet_process::ownership::models::Claim {
            project_dir: &self.project_dir,
            location_id: self.location_id,
            claim_id,
            names,
        }
    }
}

impl LocalSpawn {
    /// A child whose ownership could not be completed is killed before the error is returned.
    pub fn spawn(mut self) -> Result<tokio::process::Child, ControlError> {
        let mut child = self.command.spawn()?;
        if let Err(error) = child
            .id()
            .ok_or_else(|| std::io::Error::other("worker exited before it was owned"))
            .and_then(|id| start_worker(self.ownership, id))
        {
            drop(child.start_kill());
            return Err(error.into());
        }
        Ok(child)
    }
}
