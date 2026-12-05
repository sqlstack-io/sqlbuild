//! The build's execution graph: every node a build runs, SQL and Python alike, and the one decision of
//! whether a node runs, given what its upstream nodes did.

pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
