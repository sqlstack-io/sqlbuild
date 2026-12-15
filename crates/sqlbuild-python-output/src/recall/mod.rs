//! The Recall session: its writer, sinks, events, console output, replacements and the ClickHouse store.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
