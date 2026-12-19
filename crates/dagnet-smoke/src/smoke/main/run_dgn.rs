//! In-repository test host. Discover the fixture without importing it, then run its plan.

use std::error::Error;
use std::process::{Command, Stdio};

use crate::smoke::main::_discover::discover;

/// Run the fixture in the current directory with no installed Python packages.
pub fn run_dgn() -> Result<(), Box<dyn Error>> {
    let command = std::env::args().nth(1).ok_or("expected plan or build")?;
    let plan = discover(&std::fs::read_to_string("project.py")?)?;
    match command.as_str() {
        "plan" => serde_json::to_writer(std::io::stdout().lock(), &plan)?,
        "build" => {
            let mut child = Command::new("python")
                .args([
                    "-I",
                    "-S",
                    "-B",
                    concat!(env!("CARGO_MANIFEST_DIR"), "/src/smoke/build_project.py"),
                ])
                .stdin(Stdio::piped())
                .spawn()?;
            serde_json::to_writer(child.stdin.take().ok_or("missing plan pipe")?, &plan)?;
            if !child.wait()?.success() {
                return Err("asset build failed".into());
            }
        }
        _ => return Err("expected plan or build".into()),
    }
    Ok(())
}
