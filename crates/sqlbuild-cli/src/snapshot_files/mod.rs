//! A local-process location keeps a copy of the project files of each snapshot it publishes, so a group member that runs an older version compiles that version's files.

pub(crate) mod _helpers;
pub(crate) mod constants;
pub(crate) mod main;

#[cfg(test)]
mod tests;
