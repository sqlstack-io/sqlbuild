//! A host's control plane: scheduler leadership and the ticks it decides from durable schedules, in the host's control store.
#![forbid(unsafe_code)]

pub mod preferences;
pub mod scheduler;
