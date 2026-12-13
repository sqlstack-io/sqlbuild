//! Native execution-planning phases over Python planner models and adapter callbacks.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;
pub mod models;
#[cfg(test)]
#[path = "../../tests/planner_phases/test_contracts.rs"]
mod tests;
