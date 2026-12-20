//! Control lines sent to the location child.

use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::dev_events::main::dev_control_line::dev_control_line;
use sqlbuild_orchestration::dev_events::models::DevControl;
use tokio::io::AsyncWriteExt;
use tokio::process::ChildStdin;

/// Send one control line to the location child.
pub(crate) async fn send_control(
    stdin: &mut ChildStdin,
    control: DevControl,
) -> Result<(), ControlError> {
    stdin
        .write_all(dev_control_line(control).as_bytes())
        .await?;
    stdin.flush().await?;
    Ok(())
}
