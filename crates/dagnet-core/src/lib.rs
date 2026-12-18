//! Domain-agnostic foundations: Python-compatible text helpers, a JSON emitter matching Python's
//! `json.dumps` byte for byte, and POSIX path handling.

#![forbid(unsafe_code)]

pub mod json;
pub mod posix_path;
pub mod text;
