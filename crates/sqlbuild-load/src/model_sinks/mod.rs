//! Model sinks: a model's table delivered to a SQLLoad target, its target and table keys checked by SQLLoad when the project compiles.

pub(crate) mod _helpers;
pub(crate) mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
