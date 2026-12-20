//! A host's control store on SQLite or PostgreSQL: owned transactions under one writer lock, host-supplied table prefix and change resolution, writer-turn accounting, the notes its health probe reads, and what a failed operation's cause means.
#![forbid(unsafe_code)]

pub mod causes;

pub mod snapshots;

pub mod store;

pub mod store_notes;

pub mod migrations;

pub mod writer_summary;
