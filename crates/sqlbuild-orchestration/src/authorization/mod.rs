//! Closed, scoped person permissions and serialized installation-administrator lifecycle.

pub(crate) mod _helpers;
pub(crate) mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
#[path = "../../tests/authorization/test_contracts.rs"]
pub(crate) mod tests;
