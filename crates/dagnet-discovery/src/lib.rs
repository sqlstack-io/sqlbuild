//! The project walk with Python's glob, sort and raw-name semantics, authored files read as Python's `read_text` reads them, the graph walks over what discovery finds, and the static read of Python orchestration declarations.

#![forbid(unsafe_code)]

pub mod cpython_tree;
pub mod graph;
pub mod orchestration_modules;
pub mod tree;
