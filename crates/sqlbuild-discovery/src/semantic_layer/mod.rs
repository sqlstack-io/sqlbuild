//! The project's semantic layer read as a whole: each reference a model header or semantic file makes, checked against what the project declares.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
