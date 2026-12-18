//! The project walk with Python's glob, sort and raw-name semantics, authored files read as Python's `read_text` reads them, and the graph walks over what discovery finds: reachability, paths, topological orders and cycles.

#![forbid(unsafe_code)]

pub mod graph;
pub mod tree;
