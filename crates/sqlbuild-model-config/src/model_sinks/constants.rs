//! The MODEL header keys a model's sinks are read from.

/// The MODEL header key listing the sinks that deliver the model's table.
pub const MODEL_SINKS_KEY: &str = "sinks";
/// The key of a sink entry naming its sink.
pub const SINK_TO_KEY: &str = "to";
/// The key of a sink entry narrowing the targets it delivers on.
pub const SINK_TARGETS_KEY: &str = "targets";
/// The key of a sink entry saying whether its model's full refresh reloads the destination too.
pub const SINK_FULL_REFRESH_KEY: &str = "full_refresh";
/// The key of a sink entry naming the destination table.
pub const SINK_TABLE_KEY: &str = "table";
/// The table keys SQLBuild sets itself when it hands a sink entry to SQLLoad, so an entry can't.
pub const SINK_RESERVED_KEYS: [&str; 2] = ["name", "sql"];
/// The dynamic model key that makes a build refresh it, which a sink needs.
pub const REFRESH_ON_BUILD_KEY: &str = "refresh_on_build";
