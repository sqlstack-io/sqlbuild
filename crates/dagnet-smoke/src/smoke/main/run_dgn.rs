//! In-repository test host. Discover the fixture without importing it, then run its plan.

use std::error::Error;
use std::process::{Command, Stdio};

use dagnet_api::api::models::ControlContract;

use crate::smoke::constants::OPENAPI_FLAG;
use crate::smoke::main::_dev::dev;
use crate::smoke::main::_discover::discover;

/// Run the fixture in the current directory with no installed Python packages.
pub fn run_dgn() -> Result<(), Box<dyn Error>> {
    let command = std::env::args()
        .nth(1)
        .ok_or("expected plan, build, dev or --openapi")?;
    if command == OPENAPI_FLAG {
        let contract = ControlContract::with_csrf_header("x-dgn-csrf");
        serde_json::to_writer(std::io::stdout().lock(), &contract)?;
        return Ok(());
    }
    let plan = discover(&std::fs::read_to_string("project.py")?)?;
    match command.as_str() {
        "plan" => serde_json::to_writer(std::io::stdout().lock(), &plan)?,
        "build" => build(&plan)?,
        "dev" => dev(plan)?,
        _ => return Err("expected plan, build, dev or --openapi".into()),
    }
    Ok(())
}

fn build(plan: &serde_json::Value) -> Result<(), Box<dyn Error>> {
    let mut child = Command::new("python")
        .args([
            "-I",
            "-S",
            "-B",
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/smoke/build_project.py"),
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    serde_json::to_writer(child.stdin.take().ok_or("missing plan pipe")?, plan)?;
    if !child.wait()?.success() {
        return Err("asset build failed".into());
    }
    Ok(())
}
