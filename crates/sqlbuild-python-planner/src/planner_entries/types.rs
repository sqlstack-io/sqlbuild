//! Public traits and type aliases of planner entries.

/// Each clone phase name with its seconds, in the order the phases ran.
pub type PhaseTimings = Vec<(String, f64)>;

/// A database (None for the connection's default) and schema.
pub type SchemaLocation = (Option<String>, Option<String>);
