//! The project walk with Python's glob, sort and raw-name semantics, authored files read as Python's `read_text` reads them, the graph walks over what discovery finds, the static read of Python orchestration declarations, node modules and decorated definitions, and TOML and YAML read into Python's value domain.

#![forbid(unsafe_code)]

pub(crate) mod constants;
pub mod cpython_tree;
pub mod definition_locations;
pub mod errors;
pub mod graph;
pub mod models;
pub mod node_units;
pub mod orchestration_modules;
pub mod toml;
pub mod tree;
pub mod yaml;
