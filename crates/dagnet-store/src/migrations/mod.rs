//! A host's control-store schema: creating a store, numbered migrations, and the dry-run plan.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;
pub mod models;
pub mod types;

#[cfg(any(test, feature = "test-support"))]
#[path = "../../tests/migrations/helpers.rs"]
pub mod testing;
