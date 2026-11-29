//! The native `sqb` executable: replays reused compiles, runs Python-free commands and hands the rest to Python.

#![forbid(unsafe_code)]

pub mod adhoc;
pub mod argv;
pub mod compute_logs;
pub mod cost_store;
pub(crate) mod dev_screen;
pub(crate) mod dev_session;
pub(crate) mod dev_stop;
pub mod diff_report;
pub mod dispatch;
pub mod launcher;
pub mod native_commands;
pub mod person_login;
pub mod replay;
pub mod run_selectors;
pub(crate) mod server_config;
pub mod snapshot_files;
pub(crate) mod workers;
