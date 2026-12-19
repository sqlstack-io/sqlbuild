//! Source connections: `[connections.*]` entries with a `kind` and no warehouse use, read into SQLLoad's connection types.

pub(crate) mod _helpers;
pub(crate) mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
