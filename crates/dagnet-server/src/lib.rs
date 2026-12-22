//! Serve a host's HTTP API and embedded web application.
#![forbid(unsafe_code)]

pub mod access;
pub mod acknowledgements;
pub mod api;
pub mod declarations;
pub mod events;
pub mod evidence;
pub mod groups;
pub mod health;
pub mod launchers;
pub mod platform;
pub mod process;
pub mod run_output;
pub mod runs;
pub mod scheduler;
pub mod sensors;
pub mod worker;

pub mod dev_events;
