//! Private interpreter protocol shapes owned by the location supervisor.

use crate::native_commands::models::{LoadedGeneration, LocationMetadataSync, LocationWatch};
use sqlbuild_orchestration::platform::models::{LocationRuleFailure, MissingProviderSecrets};
use sqlbuild_orchestration::warehouse_metadata::models::WarehouseStateLocation;

/// A settled publication: the watch without its local databases, its metadata sync, and the sync deferred until the warehouse connects.
pub(crate) type Settled = (
    LocationWatch,
    Option<LocationMetadataSync>,
    Option<(Vec<WarehouseStateLocation>, i64)>,
);

/// The next compile, or why no generation number was issued, with the metadata sync and the inputs it saw.
pub(crate) type NextGeneration = (
    Result<(LoadOutcome, i64), String>,
    Option<LocationMetadataSync>,
    Option<Vec<sqlbuild_cache::project_snapshot::models::PathStamp>>,
);

/// The providers a generation shows missing secrets, and the node keys that need each.
pub(crate) type GenerationSecrets = (
    Vec<MissingProviderSecrets>,
    std::collections::BTreeMap<String, Vec<String>>,
);

/// A compile's publication; or any rule findings and the error.
pub(crate) type LoadOutcome = Result<LoadedGeneration, (Option<LocationRuleFailure>, String)>;

/// A plan document and the model diffs it left out, by model, which the server stores apart.
pub(crate) type LocationPlan = (serde_json::Value, LocationPlanDiffs);

/// A group plan's members whose plans are reused, with those plans, and its other members as runtime requests, each by place in the group.
pub(crate) type MemberRequests = (Vec<(usize, LocationPlan)>, Vec<(usize, serde_json::Value)>);

/// The runtime a group plan's share is planned in, and the hold on it when the group borrowed it from its location's plan runtimes.
pub(crate) type SharePlanner<'p> = (
    tokio::sync::mpsc::Sender<crate::native_commands::models::LocationRuntimeRequest>,
    Option<crate::native_commands::models::LentRuntimes<'p>>,
);

/// The model diffs a plan document left out, by model.
pub(crate) type LocationPlanDiffs =
    std::collections::BTreeMap<String, sqlbuild_orchestration::plan_reads::models::PlanModelDiff>;

/// The frozen nodes a plan request selects, and the jobs it pins with their nodes and settings.
pub(crate) type PlanSelection<'a> = (
    &'a std::collections::BTreeSet<String>,
    &'a std::collections::BTreeMap<String, sqlbuild_orchestration::runs::models::PinnedJob>,
);

/// A plan request's settings, and the names of every setting its command gives, `warehouse` included.
pub(crate) type PlanSettings<'a> = (
    &'a std::collections::BTreeMap<String, serde_json::Value>,
    &'a std::collections::BTreeSet<String>,
);

/// What a plan previews, a build or what a clone or janitor would do, and whether a clone or janitor plans from the live warehouse.
pub(crate) type PlanPreview = (sqlbuild_orchestration::runs::models::RunCommand, bool);

/// Whether a plan request plans anew instead of returning a kept plan, and what it previews.
pub(crate) type PlanMode = (bool, sqlbuild_orchestration::runs::models::RunCommand, bool);

/// The republish trigger and the location's credential and session, for discovery's checks and health.
pub(crate) type DiscoveryControls<'a> = (
    &'a tokio::sync::watch::Sender<dagnet_commands::location::models::DevControlState>,
    (&'a str, uuid::Uuid),
);

/// What the location carries from one compile to the next: its settled state and the inputs it last compiled.
pub(crate) type CompileState = (
    Settled,
    Option<Vec<sqlbuild_cache::project_snapshot::models::PathStamp>>,
);

/// A serving location's sign-in, its work client and its poll.
pub(crate) type LocationSession<'a> = (
    &'a str,
    &'a sqlbuild_orchestration::platform::models::LocationWorkClient,
    &'a dagnet_server::platform::models::LocationWorkPoll,
);

/// The options, the runtime script, and the runtime that plans, with whether the warehouse is connected.
pub(crate) type LocationRuntime<'a> = (
    &'a crate::native_commands::models::LocationServe,
    &'a std::path::Path,
    (
        &'a tokio::sync::mpsc::Sender<crate::native_commands::models::LocationRuntimeRequest>,
        bool,
    ),
);

/// The watched files: their rules, the local databases and output folders left out, and the stamps observed.
pub(crate) type WatchedFiles<'a> = (
    &'a sqlbuild_cache::project_snapshot::models::SnapshotRules,
    (&'a [std::path::PathBuf], &'a [std::path::PathBuf]),
    &'a [sqlbuild_cache::project_snapshot::models::PathStamp],
);

/// Where the watcher shares the inputs plan slots plan against, or nothing while no generation serves them.
pub(crate) type PlanInputsSender = tokio::sync::watch::Sender<
    Option<std::sync::Arc<crate::native_commands::models::PlanSlotInputs>>,
>;

/// How a serving location polls for its other work: its work client, its poll with the refusals it counts with the plan slots, and the published generation with the sender of `sqb dev`'s controls.
pub(crate) type WorkPolling<'a> = (
    &'a sqlbuild_orchestration::platform::models::LocationWorkClient,
    (
        &'a dagnet_server::platform::models::LocationWorkPoll,
        &'a tokio::sync::Mutex<dagnet_commands::location::models::WorkRefusals>,
    ),
    (
        Option<i64>,
        &'a tokio::sync::watch::Sender<dagnet_commands::location::models::DevControlState>,
    ),
);

pub(crate) type AdminDone = dagnet_commands::admin::models::AdminDone<
    sqlbuild_orchestration::platform::models::LocationWorkRecord,
>;
