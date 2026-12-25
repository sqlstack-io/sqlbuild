//! Names the declaration reads compare against.

/// What a withheld setting shows instead of its value.
pub(crate) const WITHHELD_SETTING: &str = "[REDACTED]";

/// Settings that name another target; a value that isn't a target name, such as a state path, is withheld.
pub(crate) const DEFER_SETTING_PREFIX: &str = "defer_";

/// The key prefix of seed nodes, which a job that loads them builds for every reader.
pub(crate) const SEED_KEY_PREFIX: &str = "seed:";

/// Added under a job group's cycles when one of their waits reads a seed or a node several members build.
pub const SHARED_READ_HINT: &str = "hint: a wait in this cycle reads a seed or a node that more than one \
member builds, so every member that reads it waits for all of its builders; give seeds and shared nodes \
their own job that runs first";

/// The snapshot documents that declare jobs, groups and triggers.
pub(crate) const DEFINITION_DOCUMENTS: [&str; 3] = ["jobs", "groups", "triggers"];
