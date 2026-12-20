use std::path::Path;

/// The host release and executable pair that can serve an invocation.
#[derive(Debug)]
pub struct LaunchContext<'a> {
    pub domain: &'a str,
    pub version: &'a str,
    pub program: &'a Path,
    pub python_cli: &'a Path,
}
