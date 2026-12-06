//! The compiled-project snapshot written and read across processes: models, resources, declarations, roles and its worker.

pub(crate) mod _helpers;
pub(crate) mod constants;
pub mod main;
pub mod models;
pub mod types;

#[cfg(test)]
mod tests;
