use crate::workers::models::WorkerExit;

/// Why a worker's run ended when the worker stopped without reporting its result.
pub fn unreported_exit(exit: Option<WorkerExit>) -> String {
    match exit {
        Some(WorkerExit::Code(code)) => {
            format!("the worker exited with code {code} without reporting a result")
        }
        _ => "the worker stopped without reporting a result".into(),
    }
}
