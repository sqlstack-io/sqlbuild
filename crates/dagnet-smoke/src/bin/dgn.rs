//! In-repository test host. Discover the fixture without importing it, then run its plan.

use std::error::Error;

use dagnet_smoke::smoke::main::run_dgn::run_dgn;

fn main() -> Result<(), Box<dyn Error>> {
    run_dgn()
}
