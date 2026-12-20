use crate::workers::models::WorkerExit;

/// How a worker's exit reads in the server log, after "Worker for run `<id>`".
pub fn exited(exit: WorkerExit) -> String {
    match exit {
        WorkerExit::Code(code) => format!("exited with code {code}"),
        WorkerExit::Absent => {
            "is gone: its container or process no longer exists, or its container never started"
                .into()
        }
    }
}
