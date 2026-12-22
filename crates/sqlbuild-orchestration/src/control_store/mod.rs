//! SQLBuild's control store: opening it with SQLBuild's host hooks and a server's configured pool.

pub(crate) mod constants;
pub mod main;

#[cfg(test)]
#[path = "../../tests/control_store/test_contracts.rs"]
pub(crate) mod tests;
