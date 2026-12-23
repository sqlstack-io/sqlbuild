//! Star walk regression inputs.

#[derive(Debug)]
pub(crate) struct StarWalkTestCase {
    pub(crate) description: &'static str,
    pub(crate) sql: fn() -> String,
    pub(crate) expected_names: &'static [&'static str],
}
