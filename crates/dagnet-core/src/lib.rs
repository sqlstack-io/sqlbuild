//! Domain-agnostic foundations: SHA-256 hex digests, Python-compatible text, a `json.dumps`-exact emitter and POSIX paths.

#![forbid(unsafe_code)]

pub mod command_output;
pub mod digest;
pub mod json;
pub mod posix_path;
pub mod snapshot;
pub mod text;
