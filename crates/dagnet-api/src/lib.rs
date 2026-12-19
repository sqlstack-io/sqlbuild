//! A host's control API contract: error bodies that name a failing control database, bounded JSON request bodies, and the outbound client every location and worker uses.
#![forbid(unsafe_code)]

pub mod api;

pub mod releases;

pub mod tls;
