//! Domain-agnostic foundations: Python-compatible text, a `json.dumps`-exact emitter and POSIX paths.

#![forbid(unsafe_code)]

pub mod json;
pub mod posix_path;
pub mod snapshot;
pub mod text;
