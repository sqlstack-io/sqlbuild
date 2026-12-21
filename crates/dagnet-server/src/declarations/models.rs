use crate::launchers::models::RunResources;
use crate::scheduler::models::TriggerStatus;
use chrono::{DateTime, Utc};
use dagnet_control::scheduler::models::Schedule;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use uuid::Uuid;
/// Selections have already been resolved by the code location against the compiled snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobDefinition<W: Default + PartialEq> {
    pub description: String,
    pub selection: BTreeSet<String>,
    #[serde(default)]
    pub settings: BTreeMap<String, serde_json::Value>,
    /// Each pool the job takes, with its amount and the pool's limit on the target.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pools: BTreeMap<String, PoolSlots>,
    /// The most of the job's nodes a run builds at once on the target; absent from older snapshots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_concurrency: Option<ResolvedConcurrency>,
    /// The selectors as written, for display; `selection` is what runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude: Option<String>,
    /// The targets the declaration is limited to; empty for every target.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub targets: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_at: Option<DeclaredAt>,
    /// Who answers for the job, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Overlap::is_queue")]
    pub overlap: Overlap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_failure: Option<OnFailure>,
    /// The worker container's limits for this job; the launcher's `max_memory` caps memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<RunResources>,
    /// What a run of the job does; the default command is omitted.
    #[serde(default, skip_serializing_if = "Self::is_default")]
    pub work: W,
}

impl<W: Default + PartialEq> JobDefinition<W> {
    fn is_default(work: &W) -> bool {
        *work == W::default()
    }
}
/// What a schedule tick or sensor request does while a run of the same job is active; people's requests always queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Overlap {
    #[default]
    Queue,
    Skip,
}

impl Overlap {
    #[must_use]
    pub const fn is_queue(&self) -> bool {
        matches!(self, Self::Queue)
    }
}

/// A failed run reruns from failure up to `retries` times, each `retry_delay_seconds` after the last ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OnFailure {
    pub retries: u8,
    pub retry_delay_seconds: u32,
}

/// Where a declaration was written, relative to the project root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclaredAt {
    pub path: String,
    pub line: u32,
}

/// A declaration's own source as written: a job or group file, a schedule's table, a sensor's decorated function.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DeclarationSource {
    /// Relative to the project root.
    pub source_file: String,
    /// The line `code` starts on.
    pub line: u32,
    pub code: String,
}

/// The `declarations` snapshot document: each job's and group's source by job key, each trigger's by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedDeclarations {
    #[serde(default)]
    pub jobs: BTreeMap<String, DeclarationSource>,
    #[serde(default)]
    pub triggers: BTreeMap<String, DeclarationSource>,
}

/// The most of a job's nodes a run of it builds at once on its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolvedConcurrency {
    pub limit: u64,
}

/// How many slots of a pool a job takes, and the pool's limit on the job's target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PoolSlots {
    #[schema(value_type = u32)]
    pub amount: NonZeroU32,
    #[schema(value_type = u32)]
    pub limit: NonZeroU32,
}

/// A pool a job takes: its slots, the pool's limit, and the other jobs and groups taking it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PoolUse {
    pub pool: String,
    /// The slots the job asks for.
    pub amount: u32,
    /// The project's limit on the target.
    pub limit: u32,
    /// This server's `pool_caps` entry for the location and target; absent when it sets none.
    pub cap: Option<u32>,
    /// The limit on this server: the project's limit, lowered to the cap.
    pub server_limit: u32,
    /// The job asks for more slots than `server_limit`, so on this server it takes the whole pool.
    pub clamped: bool,
    pub shared_with: BTreeSet<String>,
}

/// Each launcher's `pool_caps` on this server, by location and target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerPoolCaps {
    pub launchers: BTreeMap<(Uuid, String), BTreeMap<String, NonZeroU32>>,
}

impl ServerPoolCaps {
    /// The caps of the launcher serving `target` of `location_id`; none when no launcher here serves it.
    #[must_use]
    pub fn on(&self, (location_id, target): (Uuid, &str)) -> BTreeMap<String, NonZeroU32> {
        self.launchers
            .get(&(location_id, target.to_owned()))
            .cloned()
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerDefinition {
    pub description: String,
    pub job_key: String,
    pub schedule: Schedule,
    #[serde(default)]
    pub starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub default_status: TriggerStatus,
    /// The targets the declaration is limited to; empty for every target.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub targets: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_at: Option<DeclaredAt>,
}
