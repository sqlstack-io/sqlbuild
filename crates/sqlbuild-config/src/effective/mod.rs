//! Effective configuration precedence: target selection, target merge, vars, connection, settings.

pub(crate) mod _helpers;
pub mod constants;
pub mod errors;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
