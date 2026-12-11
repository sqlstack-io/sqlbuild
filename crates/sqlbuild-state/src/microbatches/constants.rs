//! Generation names shared by the build that writes microbatch history and the readers that adopt it.

/// The prefix of a full refresh's pending generation: its completions stay under it until its rebuild is promoted and they are published under the run's own generation, so no reader adopts them before the live table has their rows.
pub const PENDING_GENERATION_PREFIX: &str = "rebuild:";
