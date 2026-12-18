//! Recall facts in the control store: sequenced control-plane events, idempotent appends with retry-conflict evidence, and the supported views.

pub(crate) mod _helpers;
pub(crate) mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
#[path = "../../tests/store_recall/test_contracts.rs"]
pub(crate) mod tests;
