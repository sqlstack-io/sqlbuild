//! A location without a worker image keeps a copy of the project files of each snapshot it publishes, so a group member that runs an older version compiles that version's files.

pub(crate) mod _helpers;
pub mod constants;
pub mod main;

#[cfg(test)]
mod tests;
