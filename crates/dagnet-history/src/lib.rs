//! Execution history: lifecycle event batches, run projection, event and run cursors, filter and
//! page validation, and the SQLite and PostgreSQL statements a host's history backends run.

#![forbid(unsafe_code)]

pub mod execution_history;
