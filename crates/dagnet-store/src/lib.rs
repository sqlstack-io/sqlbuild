//! A host's control store on SQLite or PostgreSQL: owned transactions under one writer lock, host-supplied table prefix and change resolution, writer-turn accounting and the notes its health probe reads.
#![forbid(unsafe_code)]

pub mod store;

pub mod store_notes;
