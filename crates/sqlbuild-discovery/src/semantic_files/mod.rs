//! `semantic/*.toml`: metrics across models and curated semantic views, read with source positions.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
