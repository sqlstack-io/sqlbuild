/// One served invocation: what was written and the exit code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedInvocation {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i64,
}
