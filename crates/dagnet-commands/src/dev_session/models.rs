use tokio::process::{ChildStderr, ChildStdin, ChildStdout};
/// The location child's control input, event output and log output.
#[derive(Debug)]
pub struct LocationPipes {
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
    pub stderr: ChildStderr,
}
use dagnet_store::store::errors::ControlError;
use std::collections::HashMap;
use tokio::task::{Id, JoinSet};
/// The development roles, the name each stop line gives them.
#[derive(Debug, Default)]
pub struct DevRoles {
    pub tasks: JoinSet<Result<(), ControlError>>,
    pub(crate) labels: HashMap<Id, &'static str>,
}
