//! Python-free HTTP endpoints; locations and workers have no direct database access.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;
pub mod models;
pub mod types;

#[cfg(test)]
#[path = "../../tests/api/test_contracts.rs"]
pub(crate) mod tests;
