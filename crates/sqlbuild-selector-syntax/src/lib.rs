//! The selector syntax `sqb` reads, before any project resolves it. It has no dependencies, so the web UI builds the
//! same parser to WebAssembly (`make ui-selector-wasm`).

#![forbid(unsafe_code)]

pub mod selector;
