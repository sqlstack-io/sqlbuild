//! One selector token as `sqb` parses it: its kind, value, `+` expansion and `a~b` paths, or the S-code it is refused with.

pub(crate) mod _helpers;
pub mod constants;
pub mod errors;
pub mod main;
pub mod models;

#[cfg(test)]
mod tests;
