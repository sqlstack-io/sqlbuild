use crate::workers::constants::VERSION_CHECK_TIMEOUT;
use crate::workers::models::Workers;
use dagnet_server::launchers::models::Launchers;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::declarations::models::ServerPoolCaps;
impl Workers {
    /// Each launcher's `pool_caps`, by its resolved location and target.
    pub(crate) fn pool_caps(&self) -> ServerPoolCaps {
        ServerPoolCaps {
            launchers: self
                .configuration
                .locations()
                .map(|launcher| {
                    let scope = launcher.scope();
                    (
                        (scope.location_id, scope.target.to_owned()),
                        scope.pool_caps.clone(),
                    )
                })
                .collect(),
        }
    }
}

/// Each local launcher's executable runs this server's SQLBuild release, so its workers are never refused mid-run; Docker launchers' executables are in images, which publication checks.
pub(in crate::workers) async fn check_executable_releases(
    configuration: &Launchers,
) -> Result<(), ControlError> {
    let server: &str = env!("CARGO_PKG_VERSION");
    for launcher in &configuration.local {
        let path = launcher.executable.display();
        let output = tokio::time::timeout(
            VERSION_CHECK_TIMEOUT,
            tokio::process::Command::new(&launcher.executable)
                .arg("--version")
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| {
            ControlError::Invalid(format!(
                "local launcher executable {path} didn't name its SQLBuild version within {}s",
                VERSION_CHECK_TIMEOUT.as_secs()
            ))
        })??;
        let shown = String::from_utf8_lossy(&output.stdout);
        let version: &str = shown
            .lines()
            .next()
            .and_then(|line| line.trim().strip_prefix("sqb "))
            .unwrap_or_default();
        if !output.status.success() || version != server {
            return Err(ControlError::Invalid(format!(
                "local launcher executable {path} runs {} and the server runs SQLBuild {server}; point the launcher at the same SQLBuild version",
                if version.is_empty() {
                    "an unknown SQLBuild version".to_owned()
                } else {
                    format!("SQLBuild {version}")
                }
            )));
        }
    }
    Ok(())
}
