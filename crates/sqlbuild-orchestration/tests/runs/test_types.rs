//! Expected queue outcomes for each real control-store backend.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::models::{RunChange, RunFailurePhase, RunWindow};
use dagnet_auth::access::models::BuiltinRole;
use dagnet_server::group_outcomes::models::JobGroupRootFailure;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::RerunRequest;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunOrigin, RunReasonCode};

pub(crate) use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::store_test_types::Backend;

pub(crate) struct PersonRunPermissionTestCase {
    pub(crate) description: &'static str,
    pub(crate) role: BuiltinRole,
    pub(crate) settings_range: std::ops::Range<usize>,
    pub(crate) expected_allowed: bool,
}

pub(crate) struct QueueStateTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_claim_order: [u128; 3],
}

pub(crate) struct ScopedClaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_selected_run: u128,
    pub(crate) expected_unscoped_run: u128,
}

pub(crate) struct PriorityClaimsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_initial_claims: [u128; 2],
    pub(crate) expected_claim_events: usize,
    pub(crate) expected_terminal_events: usize,
}

pub(crate) struct GroupLimitTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_unblocked_run: u128,
}

pub(crate) struct WaitingMembersClaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the claim takes a run while every queued member waits.
    pub(crate) expected_claimed: bool,
}

pub(crate) struct FailedUpstreamClaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The job of the run the claim takes after failing the member it waits for.
    pub(crate) expected_claimed: Option<&'static str>,
}

pub(crate) struct BacklogClaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_independent_run: u128,
}

pub(crate) struct CoalescedRunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_runs: usize,
}

/// A manual run of the job queued before its schedule's tick falls due, narrowed at launch to `select` when it names any.
pub(crate) struct CoveringRunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) select: &'static [&'static str],
    pub(crate) expected_covered: bool,
}

pub(crate) struct ClaimFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_run: u128,
}

/// A group run page reading its family of runs on one backend.
pub(crate) struct RunFamilyTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How many runs a read at the version held carries while the group's first member is claimed.
    pub(crate) expected_carried_under_way: usize,
}

pub(crate) struct WorkerStopTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The cancelled run's `worker_stop` as JSON.
    pub(crate) expected_stop: serde_json::Value,
}

pub(crate) struct RunLifecycleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_status: RunStatus,
}

/// Node facts a worker reports, with the outcome and reason the run they finish must end with.
pub(crate) struct RunVerdictTestCase {
    pub(crate) description: &'static str,
    /// The case's run, which the case queues and finishes on its own.
    pub(crate) run_number: u128,
    /// Each node's outcome and the node it was skipped because of.
    pub(crate) nodes: [(&'static str, NodeOutcome, Option<&'static str>); 2],
    pub(crate) expected_outcome: RunOutcome,
    pub(crate) expected_reason: Option<&'static str>,
    /// A finish the server refuses because the node facts do not give it.
    pub(crate) expected_refused: RunOutcome,
}

pub(crate) struct RerunExecutionTestCase {
    pub(crate) description: &'static str,
    pub(crate) request: RerunRequest,
    pub(crate) expected_applied: bool,
    pub(crate) expected_selection: BTreeSet<String>,
    pub(crate) expected_jobs: &'static [&'static str],
}

pub(crate) struct LiveWorkerTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_status: RunStatus,
    pub(crate) expected_max_age_ms: u64,
}

pub(crate) struct RunMonitorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_statuses: [RunStatus; 5],
}

pub(crate) struct MonitorBacklogTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) run_count: usize,
    pub(crate) expected_batches: [usize; 3],
}

/// One monitor pass over each of `stale` silent running workers, on a fresh store each.
pub(crate) struct MonitorTurnTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) stale: (usize, usize),
    /// How many runs each pass marks unresponsive.
    pub(crate) expected_marked: (usize, usize),
}

/// A job's schedule ticks while each of `retries` of its retries waits out its delay, on a fresh store each.
pub(crate) struct TriggerQueueReadTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) retries: (usize, usize),
    /// Whether each tick requests a new run, since a waiting retry never covers one.
    pub(crate) expected_requested: (bool, bool),
}

/// A group of each of `members` queued member jobs whose snapshot becomes unreadable, on a fresh store each: the larger group's costliest writer turn issues `expected_added_statements` more than the smaller's, counting none when it issues fewer, and afterwards every member holds `expected_member_status` and the group `expected_group_status`, each as `kind status`.
pub(crate) struct UnreadableGroupCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) members: (usize, usize),
    pub(crate) expected_added_statements: usize,
    pub(crate) expected_member_status: &'static str,
    pub(crate) expected_group_status: &'static str,
}

/// A group of `members` queued member jobs whose snapshot becomes unreadable, where the scheduler fails one page of it and stops: whether that page leaves `expected_more`, the statuses then, `expected_stopped`, and after the next scheduler pass, `expected_resumed`, each as `kind status` counts, and whether that pass's claim launches anything, `expected_claimed`.
pub(crate) struct InterruptedUnreadableGroupTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) members: usize,
    pub(crate) expected_more: bool,
    pub(crate) expected_stopped: &'static [(&'static str, usize)],
    pub(crate) expected_resumed: &'static [(&'static str, usize)],
    pub(crate) expected_claimed: bool,
}

pub(crate) struct LockedParentTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_locked: [(&'static str, usize); 2],
    pub(crate) expected_resumed: [(&'static str, usize); 2],
}

pub(crate) struct AdmissionParent {
    pub(crate) holds: &'static [&'static str],
    pub(crate) children: &'static [&'static [&'static str]],
}

pub(crate) struct GroupAdmissionTestCase {
    pub(crate) description: &'static str,
    pub(crate) limits: &'static [(&'static str, u32)],
    pub(crate) parents: &'static [AdmissionParent],
    pub(crate) expected_running: usize,
}

pub(crate) struct GroupChildLimitTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_claimed_together: usize,
    pub(crate) expected_jobs: BTreeSet<&'static str>,
}

pub(crate) struct GroupQueueTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) group_count: usize,
    pub(crate) node_count: usize,
    pub(crate) expected_max_claim_millis: u128,
    pub(crate) expected_max_claim_statements: usize,
}

pub(crate) struct MixedAdmissionTestCase {
    pub(crate) description: &'static str,
    pub(crate) physical_priority: i64,
    pub(crate) parent_priority: i64,
    pub(crate) expected_selections: [&'static str; 2],
}

/// Who runs an ad-hoc case: Admin, Developer, Operator, a person with no role, or one whose project role may build by hand but not rerun.
#[derive(Clone, Copy)]
pub(crate) enum AdhocPerson {
    Admin,
    Developer,
    Operator,
    Stranger,
    Builder,
}

/// The people the ad-hoc fixture provisions.
pub(crate) struct AdhocPeople {
    pub(crate) admin: Uuid,
    pub(crate) developer: Uuid,
    pub(crate) operator: Uuid,
    pub(crate) stranger: Uuid,
    pub(crate) builder: Uuid,
}

impl AdhocPeople {
    pub(crate) fn of(&self, person: AdhocPerson) -> Uuid {
        match person {
            AdhocPerson::Admin => self.admin,
            AdhocPerson::Developer => self.developer,
            AdhocPerson::Operator => self.operator,
            AdhocPerson::Stranger => self.stranger,
            AdhocPerson::Builder => self.builder,
        }
    }
}

/// One person's command: what its dry run decides and what launching it does.
pub(crate) struct AdhocCommandTestCase {
    pub(crate) description: &'static str,
    pub(crate) person: AdhocPerson,
    pub(crate) command: &'static [&'static str],
    pub(crate) priority: i64,
    pub(crate) reason: &'static str,
    pub(crate) expected_check: serde_json::Value,
    pub(crate) expected_launch: Result<bool, u16>,
}

/// A person's build that names past runs: what its dry run decides, how it goes beyond them, and what launching it does.
pub(crate) struct RerunScopeTestCase {
    pub(crate) description: &'static str,
    pub(crate) person: AdhocPerson,
    pub(crate) command: &'static [&'static str],
    pub(crate) expected_check: serde_json::Value,
    pub(crate) expected_beyond: Option<&'static str>,
    pub(crate) expected_launch: Result<bool, (u16, Option<&'static str>)>,
}

/// A rerun a person starts from a run's page, a build naming that run: the run it names, and what the new run records about its job and its source.
pub(crate) struct RunPageRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) person: AdhocPerson,
    /// The selection after `build`, with `{source}` standing for the source run's ID.
    pub(crate) select: &'static str,
    /// The run named: the job run, the ad-hoc run, a seed job's run, or the first case's rerun.
    pub(crate) source: RerunSource,
    /// What the new run records about its job and its source, with `{source}` standing for the source run's ID and `{job_run}` for the job run's.
    pub(crate) expected_record: serde_json::Value,
}

/// Which run a run-page rerun names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RerunSource {
    Job,
    Adhoc,
    SeedJob,
    Rerun,
}

/// A build naming a run still under way: what its dry run selects and what it reports the run had failed and skipped so far.
pub(crate) struct RunSoFarTestCase {
    pub(crate) description: &'static str,
    pub(crate) command: &'static [&'static str],
    pub(crate) expected_selection: &'static [&'static str],
    /// The named run as written, and how many nodes it had failed and how many those failures block.
    pub(crate) expected_so_far: (&'static str, usize, usize),
}

/// A rerun's frozen selection against what its one named run selected and failed.
pub(crate) struct RerunAuditTestCase {
    pub(crate) description: &'static str,
    pub(crate) selection: &'static [&'static str],
    pub(crate) expected_within: bool,
}

/// The CLI's planner reduced to exact keys, `job:`, `run:`, `failed:` and `skipped:` terms (`+`, `,`) and a few flags.
pub(crate) struct ExactKeyPlanner;

/// Every test's publications share one cache; snapshot IDs and scopes are unique per test.
static EXACT_KEY_PUBLICATIONS: crate::snapshots::models::PublicationCache =
    crate::snapshots::models::PublicationCache::new();

impl crate::runs::types::CommandPlanner for ExactKeyPlanner {
    fn preparer(&self) -> crate::runs::types::Preparer {
        |resources: Vec<crate::runs::models::PlannerResource>,
         jobs: crate::runs::models::PublishedJobs|
         -> std::sync::Arc<dyn crate::runs::types::PreparedPublication> {
            std::sync::Arc::new(ExactKeyPublication { resources, jobs })
        }
    }

    fn publications(&self) -> &crate::snapshots::models::PublicationCache {
        &EXACT_KEY_PUBLICATIONS
    }
}

/// One publication as [`ExactKeyPlanner`] prepared it.
#[derive(Debug)]
pub(crate) struct ExactKeyPublication {
    resources: Vec<crate::runs::models::PlannerResource>,
    jobs: crate::runs::models::PublishedJobs,
}

impl crate::runs::types::PreparedPublication for ExactKeyPublication {
    /// The IDs `run:`, `failed:` and `skipped:` terms name.
    fn run_selector_ids(&self, texts: &[String]) -> std::collections::BTreeSet<String> {
        texts
            .iter()
            .flat_map(|text| text.split(','))
            .filter_map(|part| past_run_part(part.trim_end_matches('+')))
            .map(|(_, id)| id.to_owned())
            .collect()
    }

    /// Exact keys only: each token names one published key, and an unknown one is refused with its position.
    fn evaluate(
        &self,
        (select, exclude): (&str, &str),
        _past: &crate::runs::types::PastRuns,
    ) -> Result<Vec<String>, Box<dagnet_server::runs::models::SelectionProblem>> {
        let known = |field: dagnet_server::runs::models::SelectionField, text: &str| {
            let mut keys: std::collections::BTreeSet<String> = Default::default();
            for token in text.split(' ').filter(|token| !token.is_empty()) {
                if !self.resources.iter().any(|resource| resource.key == token) {
                    let start = text.find(token).unwrap_or_default();
                    return Err(Box::new(dagnet_server::runs::models::SelectionProblem {
                        code: Some("S007".into()),
                        message: format!("unknown selector name '{token}'"),
                        help: None,
                        location: Some(dagnet_server::runs::models::SelectionLocation {
                            field,
                            token: token.to_owned(),
                            start: u32::try_from(start).unwrap_or_default(),
                            end: u32::try_from(start + token.len()).unwrap_or_default(),
                        }),
                        suggestions: Vec::new(),
                        refused: None,
                    }));
                }
                keys.insert(token.to_owned());
            }
            Ok(keys)
        };
        let selected = known(dagnet_server::runs::models::SelectionField::Select, select)?;
        let excluded = known(
            dagnet_server::runs::models::SelectionField::Exclude,
            exclude,
        )?;
        let selected = if select.trim().is_empty() {
            self.resources
                .iter()
                .map(|resource| resource.key.clone())
                .collect()
        } else {
            selected
        };
        Ok(selected.difference(&excluded).cloned().collect())
    }

    /// `build job_group:<group>` or `build job_group:<group>,<narrowing>` alone: each member as `build job:<member>`, narrowed the same way.
    fn grouped_build(
        &self,
        command: &[String],
        _past: &crate::runs::types::PastRuns,
    ) -> Result<Option<crate::runs::types::JobGroupBuild>, String> {
        let named = match command {
            [verb, token] if verb == "build" => token.strip_prefix("job_group:"),
            _ => None,
        };
        let (group, narrowing) = match named.map(|named| named.split_once(',')) {
            Some(Some((group, narrowing))) => (Some(group), format!(",{narrowing}")),
            Some(None) => (named, String::new()),
            None => (None, String::new()),
        };
        let members = group.and_then(|group| Some((group, self.jobs.groups.get(group)?)));
        Ok(members.map(|(group, members)| {
            let commands = members
                .iter()
                .map(|member| {
                    (
                        member.clone(),
                        vec!["build".into(), format!("job:{member}{narrowing}")],
                    )
                })
                .collect();
            crate::runs::types::JobGroupBuild::Members(group.to_owned(), commands)
        }))
    }

    /// One entry per published kind.
    fn vocabulary(&self) -> crate::runs::models::SelectionVocabulary {
        let mut kinds: std::collections::BTreeMap<String, u64> = Default::default();
        for resource in &self.resources {
            let kind = resource.key.split_once(':').map_or("", |(kind, _)| kind);
            *kinds.entry(kind.to_owned()).or_default() += 1;
        }
        crate::runs::models::SelectionVocabulary {
            kinds: kinds
                .into_iter()
                .map(|(value, count)| crate::runs::models::VocabularyEntry { value, count })
                .collect(),
            ..Default::default()
        }
    }

    fn plan(
        &self,
        command: &[String],
        past: &crate::runs::types::PastRuns,
    ) -> Result<crate::runs::models::CommandPlan, String> {
        let resources = &self.resources;
        let mut plan = crate::runs::models::CommandPlan {
            verb: command.first().cloned().unwrap_or_default(),
            selection: Default::default(),
            settings: Default::default(),
            jobs: Default::default(),
            job_settings: Default::default(),
            inherited_window: false,
            named_sinks: Default::default(),
        };
        let mut excluded: std::collections::BTreeSet<String> = Default::default();
        let mut excluding = false;
        let mut tokens = command.iter().skip(1);
        while let Some(token) = tokens.next() {
            let keys: Vec<String> = match token.as_str() {
                "--full-refresh" => {
                    plan.settings
                        .insert("full_refresh".into(), serde_json::json!(true));
                    continue;
                }
                "--no-load-sources" => {
                    plan.settings
                        .insert("load_sources".into(), serde_json::json!(false));
                    continue;
                }
                "--load" | "--reload" => {
                    let name = if token == "--load" {
                        "load_sources"
                    } else {
                        "reload"
                    };
                    plan.settings.insert(name.into(), serde_json::json!(true));
                    continue;
                }
                "--vars" => {
                    let text = tokens.next().ok_or("--vars needs a JSON object")?;
                    let vars: serde_json::Value =
                        serde_json::from_str(text).map_err(|error| error.to_string())?;
                    plan.settings.insert("vars".into(), vars);
                    continue;
                }
                "--from" => {
                    let origin = tokens.next().ok_or("--from needs a target")?;
                    plan.settings
                        .insert("from_target".into(), serde_json::json!(origin));
                    continue;
                }
                "--retention-days" | "--direct-state-history-versions" => {
                    let count: i64 = tokens
                        .next()
                        .and_then(|text| text.parse().ok())
                        .ok_or("a janitor count needs a whole number")?;
                    plan.settings.insert(
                        token.trim_start_matches("--").replace('-', "_"),
                        serde_json::json!(count),
                    );
                    continue;
                }
                "--warehouse" => {
                    let name = tokens.next().ok_or("--warehouse needs a name")?;
                    plan.settings
                        .insert("warehouse".into(), serde_json::json!(name));
                    continue;
                }
                "--select" | "--exclude" => {
                    excluding = token == "--exclude";
                    continue;
                }
                "--no-inherit" => continue,
                term => {
                    let mut parts = term.split(',').map(|part| self.part_keys(part, past));
                    let mut keys = parts.next().unwrap_or_else(|| Ok(Default::default()))?;
                    for part in parts {
                        let part = part?;
                        keys.retain(|key| part.contains(key));
                    }
                    keys.into_iter().collect()
                }
            };
            if excluding {
                excluded.extend(keys);
            } else {
                plan.selection.extend(keys);
            }
        }
        if plan.selection.is_empty() && !excluded.is_empty() {
            plan.selection = resources
                .iter()
                .map(|resource| resource.key.clone())
                .collect();
        }
        plan.selection.retain(|key| !excluded.contains(key));
        // As the CLI's planner: a load is a build of its sources with loading on and no tests or audits.
        if plan.verb == "load" {
            for name in ["run_tests", "run_audits"] {
                plan.settings.insert(name.into(), serde_json::json!(false));
            }
            if !plan.settings.contains_key("reload") {
                plan.settings
                    .insert("load_sources".into(), serde_json::json!(true));
            }
        }
        Ok(plan)
    }
}

impl ExactKeyPublication {
    /// The keys one intersected part names: an exact key, `job:NAME`, or a past run's nodes, with `+` adding descendants.
    fn part_keys(
        &self,
        part: &str,
        past: &crate::runs::types::PastRuns,
    ) -> Result<std::collections::BTreeSet<String>, String> {
        let bare = part.trim_end_matches('+');
        let mut keys: std::collections::BTreeSet<String> = match past_run_part(bare) {
            Some((kind, id)) => {
                let run = past.get(id).ok_or(format!("no run '{id}'"))?;
                match kind {
                    "run" => run.selected.clone(),
                    "failed" => run.failed.clone(),
                    _ => run.skipped.clone(),
                }
            }
            None if self.resources.iter().any(|resource| resource.key == bare) => {
                std::iter::once(bare.to_owned()).collect()
            }
            None => {
                let name: Option<&str> = bare
                    .strip_prefix("job:")
                    .or_else(|| bare.strip_prefix("job_group:"));
                if let Some(conflict) = name.and_then(|name| self.warehouse_conflict(name)) {
                    return Err(conflict);
                }
                name.and_then(|name| self.jobs.selections.get(name))
                    .cloned()
                    .ok_or(format!("{bare} is not available for ad-hoc runs"))?
            }
        };
        let mut grown = part.ends_with('+');
        while grown {
            let dependents: Vec<String> = self
                .resources
                .iter()
                .filter(|resource| !keys.contains(&resource.key))
                .filter(|resource| resource.deps.iter().any(|dep| keys.contains(dep)))
                .map(|resource| resource.key.clone())
                .collect();
            grown = !dependents.is_empty();
            keys.extend(dependents);
        }
        Ok(keys)
    }
}

impl ExactKeyPublication {
    /// As the CLI's planner refuses one build of a group: two members giving one node different warehouses fail with S027.
    fn warehouse_conflict(&self, group: &str) -> Option<String> {
        let members: &Vec<String> = self.jobs.groups.get(group)?;
        let warehouse = |job: &str| {
            self.jobs
                .settings
                .get(job)
                .and_then(|settings| settings.get("warehouse"))
        };
        for (index, first) in members.iter().enumerate() {
            for second in &members[index + 1..] {
                let (Some(left), Some(right)) = (
                    self.jobs.selections.get(first),
                    self.jobs.selections.get(second),
                ) else {
                    continue;
                };
                if let Some(node) = left.intersection(right).next()
                    && warehouse(first) != warehouse(second)
                {
                    return Some(format!(
                        "S027: {node} is selected through jobs {first} and {second}, which set warehouse differently"
                    ));
                }
            }
        }
        None
    }
}

/// A `run:`, `failed:` or `skipped:` part as its kind and the run ID it names.
fn past_run_part(part: &str) -> Option<(&str, &str)> {
    let (kind, id) = part.split_once(':')?;
    ["run", "failed", "skipped"]
        .contains(&kind)
        .then_some((kind, id))
}

pub(crate) struct NarrowingDenialTestCase {
    pub(crate) description: &'static str,
    pub(crate) select: &'static [&'static str],
    pub(crate) exclude: &'static [&'static str],
    pub(crate) expected_denied: bool,
}

pub(crate) struct JobSubsetTestCase {
    pub(crate) description: &'static str,
    pub(crate) job_key: &'static str,
    pub(crate) select: &'static [&'static str],
    pub(crate) exclude: &'static [&'static str],
    /// The frozen selection, or `None` when the request is refused as invalid.
    pub(crate) expected_selection: Option<&'static [&'static str]>,
    /// The refusal's message; `None` when the request is accepted.
    pub(crate) expected_refusal: Option<&'static str>,
}

/// A rerun of an ad-hoc build that pinned `nightly` to orders and inventory and `weekly` to inventory.
pub(crate) struct PinnedRerunTestCase {
    pub(crate) description: &'static str,
    /// The source run's ID, unique per case.
    pub(crate) source_id: u128,
    pub(crate) nodes: &'static [&'static str],
    /// Each pinned job's nodes in the rerun's frozen request.
    pub(crate) expected_jobs: &'static [(&'static str, &'static [&'static str])],
}

/// A member's permissions, the jobs an ad-hoc build pins with the build-wide settings they give, and what launching it needs.
pub(crate) struct PinnedPermissionTestCase {
    pub(crate) description: &'static str,
    /// The roles document generation that grants the member `permissions`.
    pub(crate) generation: i64,
    pub(crate) permissions: &'static [&'static str],
    /// Each pinned job: its name, nodes and settings as JSON.
    pub(crate) jobs: &'static [(&'static str, &'static [&'static str], &'static str)],
    pub(crate) job_settings: &'static str,
    /// The command line's own settings, as JSON.
    pub(crate) settings: &'static str,
    /// The dry run's `[action, allowed, reason]` for each permission, as JSON.
    pub(crate) expected_permissions: &'static str,
    /// The launch, or the reason it is refused.
    pub(crate) expected_launch: Result<(), &'static str>,
}

/// The build-wide settings a pinned job gave an ad-hoc build of `model:customers`, and what its rerun writes.
pub(crate) struct PinnedWriteSetTestCase {
    pub(crate) description: &'static str,
    pub(crate) source_id: u128,
    pub(crate) job_settings: &'static str,
    pub(crate) expected_write_set: &'static [&'static str],
}

pub(crate) struct NamedRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) nodes: &'static [&'static str],
    pub(crate) from_failure: bool,
    /// The member holds view and run.rerun on `orders` only; otherwise the administrator asks.
    pub(crate) by_member: bool,
    /// The rerun's frozen selection, or `None` when it is refused.
    pub(crate) expected_selection: Option<&'static [&'static str]>,
    pub(crate) expected_denied: bool,
}

pub(crate) struct RunNodeErrorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_message: &'static str,
}

pub(crate) struct JobDetailTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_order: [&'static str; 2],
}

#[derive(Debug)]
pub(crate) struct RetryChainTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Attempt numbers of the retries claimed, in order, while every run fails.
    pub(crate) expected_attempts: Vec<u8>,
    /// The wait a one-hour retry delay shows while the retry is queued.
    pub(crate) expected_delayed_attempt: u8,
}

/// On SQLite, `history.0` and then `history.1` finished runs of one target with worker logs, whose logs are pruned to the newest 25 and then to the newest 20: the larger store's costliest writer turn of the second pruning takes at most `expected_most_growth_percent` percent of the smaller's VM steps, and each prunes `expected_pruned` logs.
pub(crate) struct RunLogCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) history: (i64, i64),
    pub(crate) expected_most_growth_percent: u64,
    pub(crate) expected_pruned: usize,
}

/// A Recall delivery report a test sends, as `RunLogRetentionTestCase::delivery_reports` describes.
pub(crate) type DeliveryReport = (u64, Option<i64>, i64, Option<&'static str>, Option<i64>);

pub(crate) struct RunLogRetentionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The Recall delivery reports the target sends before pruning, oldest first, as runs missing, hours since the oldest of them ended, minutes since the report, the pass's error, and the days back of the day whose listing that read the oldest run in its daily slice sent it instead; any report keeps runs by age alone.
    pub(crate) delivery_reports: &'static [DeliveryReport],
    /// The server's `run_log_days` each report's pass listed with; `None` for a report that carries none.
    pub(crate) report_run_log_days: Option<u16>,
    /// The days of the store's retention each report's pass listed from; `None` for a report that names no start.
    pub(crate) report_retention_days: Option<i64>,
    /// Where in the fixture this case's expectations are, as a JSON pointer.
    pub(crate) expectations: &'static str,
    pub(crate) expected_artifacts: i64,
    pub(crate) expected_runs: i64,
}

/// What a member of a group does once the job it depends on has failed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MemberReaction {
    /// It runs, and the worker skips these nodes, each because of the failed node named.
    Runs(Vec<(&'static str, &'static str)>),
    /// The group ends it without running: its nodes are skipped because of the failed node.
    Skipped,
}

pub(crate) struct GroupDependencyTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group's `dependency_failure` document: each member whose policy is not `partial`.
    pub(crate) dependency_failure: serde_json::Value,
    /// The failing staging node's model config; `critical` only marks it for `sqb review`.
    pub(crate) failed_config: serde_json::Value,
    pub(crate) expected_marts: MemberReaction,
    pub(crate) expected_inventory: MemberReaction,
}

/// A member with one retry that fails once in a group run a person started, or in the one the group's own retry queued.
pub(crate) struct MemberRetryBudgetTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Group runs that fail before the one under test, each queuing the next as the group's own retry.
    pub(crate) failed_group_runs: usize,
    /// How the member's retry ends, and then the member held back behind it.
    pub(crate) retry_outcome: (
        dagnet_server::runs::models::NodeOutcome,
        dagnet_server::runs::models::RunOutcome,
    ),
    pub(crate) marts_outcome: (
        dagnet_server::runs::models::NodeOutcome,
        dagnet_server::runs::models::RunOutcome,
    ),
    /// Each member run claimed after the member's first try failed: its job and member attempt.
    pub(crate) expected_claims: &'static [(&'static str, Option<u8>)],
    pub(crate) expected_group: dagnet_server::groups::models::RunStatus,
}

pub(crate) struct GroupMemberRetryTestCase {
    /// How the member's node ended the attempt that retries.
    pub(crate) first_outcome: dagnet_server::runs::models::NodeOutcome,
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The failing member's `retry_delay_seconds`.
    pub(crate) delay_seconds: u32,
    /// The member events the group run's timeline shows, in order.
    pub(crate) expected_messages: &'static [&'static str],
}

pub(crate) struct RoundTripGroupTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each member's jobs it waits for, as publication freezes them.
    pub(crate) expected_waits: serde_json::Value,
    /// The order the group launches its members in.
    pub(crate) expected_order: &'static [&'static str],
}

pub(crate) struct ProjectLimitTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) project_limit: u32,
    pub(crate) server_cap: Option<u32>,
    pub(crate) expected_running_per_location: usize,
}

pub(crate) struct WaitReasonTestCase {
    pub(crate) description: &'static str,
    /// Each node's upstream nodes.
    pub(crate) deps: &'static [(&'static str, &'static [&'static str])],
    pub(crate) jobs: serde_json::Value,
    pub(crate) waits: serde_json::Value,
    pub(crate) expected_reasons: serde_json::Value,
}

pub(crate) struct DeclarationCheckTestCase {
    pub(crate) description: &'static str,
    pub(crate) jobs: serde_json::Value,
    pub(crate) groups: serde_json::Value,
    pub(crate) expected_error: &'static str,
}

/// Lookups of `(location and target, snapshot)` by small numbers, and which ones built their value.
pub(crate) struct CacheLookupTestCase {
    pub(crate) description: &'static str,
    pub(crate) lookups: &'static [(u8, u8)],
    pub(crate) expected_built: &'static [bool],
}

/// Two first lookups of one snapshot, the first still building when the second arrives.
pub(crate) struct ConcurrentLookupTestCase {
    pub(crate) description: &'static str,
    pub(crate) first_value: u8,
    pub(crate) second_value: u8,
    /// The value each lookup got, how many builds ran and whether both share one value.
    pub(crate) expected_outcome: (u8, u8, usize, bool),
}

/// A lookup whose build fails, then another of the same snapshot.
pub(crate) struct FailedBuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) failure: &'static str,
    pub(crate) retried_value: u8,
    /// The failed lookup's error and the retried lookup's value.
    pub(crate) expected_outcome: (Option<&'static str>, Option<u8>),
}

/// A command checked before and after a publication adds the node it names.
pub(crate) struct NewerPublicationTestCase {
    pub(crate) description: &'static str,
    pub(crate) command: &'static [&'static str],
    pub(crate) added_node: &'static str,
    pub(crate) expected_before_error: &'static str,
    pub(crate) expected_after_selection: &'static [&'static str],
}

/// A selection's count, page of keys, next offset and refusal message.
pub(crate) type ExpectedSelection = (
    u64,
    &'static [&'static str],
    Option<u32>,
    Option<&'static str>,
);

/// One person's selection request: the count, page, next offset and refusal message it returns, or the HTTP status refusing it.
pub(crate) struct SelectionRequestTestCase {
    pub(crate) description: &'static str,
    pub(crate) person: AdhocPerson,
    pub(crate) select: &'static str,
    pub(crate) exclude: &'static str,
    pub(crate) limit: Option<u32>,
    pub(crate) expected_outcome: Result<ExpectedSelection, u16>,
}

/// A queued run: its ID, priority and each pool it takes as `(pool, amount, limit)`.
pub(crate) type PooledRun = (u128, i64, &'static [(&'static str, u32, u32)]);

pub(crate) struct PoolAmountTestCase {
    pub(crate) description: &'static str,
    pub(crate) runs: &'static [PooledRun],
    pub(crate) caps: &'static [(&'static str, u32)],
    pub(crate) expected_claimed: &'static [u128],
    pub(crate) expected_slots: &'static [(&'static str, i64)],
}

pub(crate) struct GroupMemberSettingsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each member job's `ignore_audit_failures` setting and the audit failures its run ignores.
    pub(crate) members: [(&'static str, bool, u32); 2],
    pub(crate) expected_group_status: RunStatus,
    pub(crate) expected_group_ignored: u32,
}

pub(crate) struct NodeEventResourcesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each node and check event's type, resource kind and resource name, in the order they happened.
    pub(crate) expected_named: [(&'static str, &'static str, &'static str); 4],
    /// The check result's name, check ID, result ID and rows found, as the run's events report them.
    pub(crate) expected_check: CheckFields,
    /// The check result's outcome, and why it didn't run when it is `not_run`.
    pub(crate) stored_outcome: &'static str,
    pub(crate) not_run_reason: Option<&'static str>,
    /// The check event's summary: the reason a not-run audit gives, never error text.
    pub(crate) expected_message: Option<&'static str>,
}

/// A check result's name, check ID, result ID and rows found.
pub(crate) type CheckFields = (Option<String>, Option<String>, Option<String>, Option<i64>);

pub(crate) struct NodeOfTestCase {
    pub(crate) description: &'static str,
    /// The node identity columns a run's events read selects from an event's payload.
    pub(crate) fields: &'static [(&'static str, &'static str)],
    pub(crate) expected_node: Option<(&'static str, &'static str)>,
}

/// A store upgraded from before 0.245, whose stored run requests still carry `concurrency_groups`.
pub(crate) struct StoredRequestTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The source's claim, its retry's origin, its person rerun's status and the rerun's cancellation.
    pub(crate) expected_outcomes: (bool, RunOrigin, RunStatus, RunStatus),
}

/// A job group run whose stored request an earlier release wrote with kind `group`.
pub(crate) struct StoredJobGroupRequestTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The member job the group's first claim runs, and whether that claim is the group's.
    pub(crate) expected_claim: (&'static str, bool),
}

/// One run node as the run's node list reads it back.
pub(crate) type NodeResultRow = (
    &'static str,
    &'static str,
    Option<&'static str>,
    (Option<i64>, Option<i64>, Option<i64>),
    Option<&'static str>,
);

pub(crate) struct NodeResultsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each node's key, status, materialization, (rows affected, table rows, rows so far) and why it changed nothing.
    pub(crate) expected_nodes: &'static [NodeResultRow],
    pub(crate) expected_not_run: i64,
}

/// A clone or janitor run reporting what it did to each object, and the node list it reads back.
pub(crate) struct NodeActionsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) command: crate::runs::models::RunCommand,
    /// The nodes the run froze; a janitor freezes none.
    pub(crate) selection: &'static [&'static str],
    /// The nodes the run's plan names, reported before any report, or none for a run that reports no plan.
    pub(crate) planned: Option<&'static [&'static str]>,
    /// Each reported node with its outcome and action.
    pub(crate) reports: &'static [(
        &'static str,
        dagnet_server::runs::models::NodeOutcome,
        crate::runs::models::NodeAction,
    )],
    /// Each listed node's key, status and action, in key order.
    pub(crate) expected_nodes: &'static [(&'static str, &'static str, Option<&'static str>)],
    /// The error of a change the run refuses: a node that is not one of its nodes, or a clone plan naming a node outside its selection.
    pub(crate) expected_refusal: Option<&'static str>,
}

/// What a run's node list tells each of its failed nodes about a missing secret.
pub(crate) struct MissingSecretNodesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_nodes: &'static [(&'static str, Option<&'static str>)],
}

pub(crate) struct LaunchEventTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) container_id: Option<&'static str>,
    /// The build warehouse the run's version publishes; none for an adapter without session warehouses.
    pub(crate) build_warehouse: Option<&'static str>,
    pub(crate) expected_message: &'static str,
}

/// A janitor run rerun as a whole, and the nodes its rerun claims.
pub(crate) struct JanitorRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Every node the rerun claims, in key order.
    pub(crate) expected_write_set: &'static [&'static str],
}

pub(crate) struct CancelledRerunTestCase {
    pub(crate) description: &'static str,
    /// The outcomes of `customers`, `inventory` and `orders`, in that order.
    pub(crate) outcomes: [NodeOutcome; 3],
    pub(crate) run_outcome: RunOutcome,
    /// How many times a person asked to cancel the run.
    pub(crate) cancel_requests: usize,
    pub(crate) expected_retried: Vec<&'static str>,
    pub(crate) expected_rerun: Vec<&'static str>,
}

/// The start columns a run's events read selects from an `invocation_started` event, and its message.
pub(crate) struct StartMessageTestCase {
    pub(crate) description: &'static str,
    pub(crate) fields: Vec<(&'static str, serde_json::Value)>,
    pub(crate) expected_message: Option<&'static str>,
}

/// A node the worker reports finished: its key, outcome and failure phase.
pub(crate) type ReportedNode = (
    &'static str,
    dagnet_server::runs::models::NodeOutcome,
    Option<&'static str>,
);

pub(crate) struct RunFailureEventTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) nodes: &'static [ReportedNode],
    pub(crate) failed_end_audits: &'static [&'static str],
    pub(crate) expected_summary: RunFailureSummary,
}

pub(crate) struct StoredFailurePhaseTestCase {
    pub(crate) description: &'static str,
    /// The phase as a stored run failure spells it.
    pub(crate) stored: &'static str,
    pub(crate) expected_phase: RunFailurePhase,
}

pub(crate) struct RunFailureListingTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The most store statements listing a full page of runs that all failed outside any node may issue.
    pub(crate) expected_statement_budget: usize,
}

/// The parts of a `run_failed` event a test compares; node links are relative to the run's page.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RunFailureSummary {
    pub(crate) links_to_run: bool,
    /// The first failed node's phase, link and output link.
    pub(crate) first_node: Option<(Option<String>, Option<String>, Option<String>)>,
    /// The first failed audit's name, SQLSTATE and message.
    pub(crate) first_audit: Option<(String, Option<String>, Option<String>)>,
    pub(crate) failed_audit_count: i64,
    pub(crate) succeeded_node_count: i64,
    /// Why the run failed outside any node: where, its message and the help its worker sent.
    pub(crate) error: Option<(
        crate::runs::models::RunFailurePhase,
        Option<String>,
        Option<String>,
    )>,
}

/// A typed run ID's run, and the keys it selected, failed and skipped.
pub(crate) type ExpectedPastRun = (&'static str, u128, [&'static [&'static str]; 3]);

pub(crate) struct PastRunLookupTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The run IDs as typed.
    pub(crate) ids: &'static [&'static str],
    /// Each typed ID's run, or the refusal.
    pub(crate) expected_runs: Result<Vec<ExpectedPastRun>, &'static str>,
}

/// A past run launched with cursor flags, and with or without a cursor window.
pub(crate) struct PastRunSettingsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) window: Option<RunWindow>,
    /// The settings a command selecting from the run starts from, as JSON.
    pub(crate) expected_settings: &'static str,
}

/// A finished run whose attached checks failed, some of them with errors its Recall marks as ignored.
pub(crate) struct IgnoredAuditFailuresTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The audit results on `orders.order_id` the run's Recall holds: an ignored error, or else a warning.
    pub(crate) audits: &'static [(&'static str, bool)],
    pub(crate) expected_failed: &'static [&'static str],
}

/// A rerun of a node that failed mid-run, and of what it blocked, while its job's run keeps building.
pub(crate) struct MidRunRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_waiting: &'static [&'static str],
    pub(crate) expected_handed_over: &'static [(&'static str, u128)],
    pub(crate) expected_statuses: &'static [(u128, RunStatus)],
    pub(crate) expected_still_held: &'static [(&'static str, u128)],
}

/// Each held node's holder, and each node's waiters in claim order, by run name.
pub(crate) type ClaimStage = (
    &'static [(&'static str, &'static str)],
    &'static [(&'static str, &'static [&'static str])],
);

/// A job run, two runs overlapping it in a cycle, and the job's retry, which all finish without deadlock.
pub(crate) struct OverlappingRunsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_admitted: ClaimStage,
    pub(crate) expected_after_failure: ClaimStage,
    pub(crate) expected_after_second: ClaimStage,
    pub(crate) expected_after_third: ClaimStage,
    pub(crate) expected_statuses: &'static [(&'static str, RunStatus)],
}

/// A run waiting on many nodes another run holds, as the holder gives them up.
pub(crate) struct WaitingForTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) nodes: usize,
    pub(crate) expected_last_node: &'static str,
}

/// A run waiting for a node a run in `holder_location` (0 the waiter's own, 1 another) holds, until it is released.
pub(crate) struct WaitEventsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) holder_location: usize,
    pub(crate) expected_holder: Option<u128>,
}

/// A run waiting for nodes a silent run holds, heartbeating through the wait.
pub(crate) struct WaitingHeartbeatTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_statuses: [RunStatus; 2],
}

/// Who reads a run's lineage in a run-edges case, as an index into the test's readers.
#[derive(Clone, Copy)]
pub(crate) enum EdgeReader {
    Administrator = 0,
    OrdersMember = 1,
}

/// A read of a run's lineage by `reader`, of the claimed run or of a run that does not exist.
pub(crate) struct RunEdgesTestCase {
    pub(crate) description: &'static str,
    pub(crate) reader: EdgeReader,
    pub(crate) run_id: fn(Uuid) -> Uuid,
    pub(crate) expected_edges: Option<&'static [(&'static str, &'static str)]>,
    pub(crate) expected_denied: bool,
}

/// A job retrying a node that fails while the rest of its run goes on.
pub(crate) struct MidRunRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The line the source run's log shows for the failure it retries.
    pub(crate) expected_retry_message: &'static str,
}

/// Retries a worker has claimed, retries waiting on a failed input, and a group's own retry.
pub(crate) struct RetryBoundaryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What the run's end retries once a failed input held its readers back.
    pub(crate) expected_end_retry: &'static [&'static str],
}

/// DuckShop's member-retry group run with its staging member claimed.
pub(crate) struct MemberRetryGroup {
    pub(crate) context: dagnet_auth::credentials::models::AuditContext,
    pub(crate) location_id: uuid::Uuid,
    /// The location's administrator, and the support person, who may only view.
    pub(crate) people: (uuid::Uuid, uuid::Uuid),
    /// The administrator's session credential, for requests to the server's API.
    pub(crate) bearer: String,
    pub(crate) group: uuid::Uuid,
    pub(crate) lease: dagnet_control::scheduler::models::SchedulerLease,
    pub(crate) staging: crate::runs::models::RunClaim,
}

/// A person's retry of a failed member, sent to the server's API while another member reports progress without pause.
pub(crate) struct BusyGroupMemberRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The answer's HTTP status, and whether the retry was new.
    pub(crate) expected_answer: (u16, bool),
    /// The retried member's attempts in the group run, oldest first, as `attempt status`.
    pub(crate) expected_attempts: &'static [&'static str],
}

/// A person's retry of a failed member whose automatic retry waits out its delay.
pub(crate) struct ReplacedMemberRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group run's lines for the member, oldest first.
    pub(crate) expected_messages: &'static [&'static str],
}

/// A person's retry of a failed member, by scope.
pub(crate) struct MemberRetryScopeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) scope: dagnet_server::runs::models::RetryMemberScope,
    /// The DuckShop orchestration case the group publishes.
    pub(crate) fixture: &'static str,
    /// How the failed attempt's customers and products nodes ended; inventory was skipped because of customers.
    pub(crate) outcomes: (
        dagnet_server::runs::models::NodeOutcome,
        dagnet_server::runs::models::NodeOutcome,
    ),
    /// The nodes the person's attempt builds.
    pub(crate) expected_selection: &'static [&'static str],
}

/// A member attempt a person's retry stopped that ends after the retry did, before the dependent member is claimed.
pub(crate) struct OutlivedRetryOutcomesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How many times the person retried the member, each while the attempt before it ran; past one, the middle attempts are still stopping when the dependent is claimed.
    pub(crate) retries: usize,
    /// The upstream nodes the dependent member is told did not succeed.
    pub(crate) expected_not_succeeded: &'static [&'static str],
}

/// A member attempt a person's retry stopped that is still running once every member has ended.
pub(crate) struct OutlivedRetryGroupTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group run's status while the stopped attempt runs, then once it ends.
    pub(crate) expected_statuses: (RunStatus, RunStatus),
}

/// The member retries a group run refuses along its life.
pub(crate) struct MemberRetryRefusalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// For a member that hasn't started, a job outside the group, a person without `run.rerun`, a member with nothing unfinished, and once the group run has ended.
    pub(crate) expected_refusals: [&'static str; 5],
}

/// A person's cancel of one member of a running group run.
pub(crate) struct MemberCancelRequestTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// For a person who may only view, a request without a reason, and a job outside the group.
    pub(crate) expected_refusals: [&'static str; 3],
    /// The cancelled member's status and reason, who cancelled it by name, and why.
    pub(crate) expected_cancelled: (RunStatus, &'static str, &'static str, &'static str),
    /// A second cancel of the member once it ended.
    pub(crate) expected_ended_refusal: &'static str,
    /// The group run's status and reason once staging succeeds.
    pub(crate) expected_group: (RunStatus, &'static str),
}

/// A person's cancel of a member's automatic retry after the member failed.
pub(crate) struct FailedMemberCancelTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group run's status once its other member ends.
    pub(crate) expected_group: RunStatus,
    /// Replaying the cancel once a person retried the member: whether it applied again.
    pub(crate) expected_replay: Result<bool, &'static str>,
    /// The group run's root failures: the failed attempt's nodes, though its retries were cancelled.
    pub(crate) expected_root_failures: Vec<JobGroupRootFailure>,
}

/// A person's cancel of a member's later attempt after the member failed and its retry recovered.
pub(crate) struct RecoveredMemberCancelTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group run's status once its other member ends.
    pub(crate) expected_group: RunStatus,
}

/// How each member of the nightly group ends, and the group run's status once they all have.
pub(crate) struct GroupWarnTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each member's node outcome and run outcome, by job.
    pub(crate) members: [(&'static str, (NodeOutcome, RunOutcome)); 3],
    pub(crate) expected_group: RunStatus,
}

/// A group run whose orders member fails, and how its automatic group retries end.
pub(crate) struct GroupRetrySweepTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the orders member ends in each group retry, in order.
    pub(crate) retry_outcomes: Vec<(NodeOutcome, RunOutcome)>,
    /// Each retry's members and their selections, its status, and how many retries it queued.
    pub(crate) expected_retries: Vec<(BTreeMap<String, BTreeSet<String>>, RunStatus, usize)>,
}

/// Two runs of the same group, the second requested while the first runs.
pub(crate) struct GroupOverlapTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The second run's status and whether it waits on the first while the first runs.
    pub(crate) expected_waiting: (RunStatus, bool),
    /// Which run each claimed member belonged to, in claim order: 0 for the first, 1 for the second.
    pub(crate) expected_order: Vec<usize>,
    pub(crate) expected_statuses: (RunStatus, RunStatus),
}

/// A group run that ended failed, and what each past-run selector naming it selects.
pub(crate) struct EndedGroupRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_group: RunStatus,
    /// Each selector prefix, with the node keys a build naming the group through it selects.
    pub(crate) expected_selections: Vec<(&'static str, Vec<&'static str>)>,
}

/// A group member that writes a node a run outside the group already holds.
pub(crate) struct GroupMemberWriteClaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each held node's holder and each node's waiters, by job, once the member is claimed.
    pub(crate) expected_while_held: (
        BTreeMap<&'static str, &'static str>,
        BTreeMap<&'static str, Vec<&'static str>>,
    ),
    /// The same once the run outside the group ends.
    pub(crate) expected_after_release: (
        BTreeMap<&'static str, &'static str>,
        BTreeMap<&'static str, Vec<&'static str>>,
    ),
    pub(crate) expected_group: RunStatus,
}

/// A person's cancel of a running member, and how each dependent's dependency policy reacts.
pub(crate) struct CancelledUpstreamTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The `skip` member's status, whether it launched, its reason and its nodes' causes.
    pub(crate) expected_skipped: (RunStatus, bool, &'static str, Vec<&'static str>),
    /// Each member that launched, with the nodes its execution skipped and why.
    pub(crate) expected_launched: BTreeMap<&'static str, Vec<(&'static str, &'static str)>>,
    /// Each launched member's status once its worker ends it.
    pub(crate) expected_launched_status: RunStatus,
    /// The group run's status and reason.
    pub(crate) expected_group: (RunStatus, &'static str),
}

/// An automatic member retry that ends before it starts, such as one its worker refuses.
pub(crate) struct UnstartedMemberRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How many automatic retries follow it once the policy's one retry is spent.
    pub(crate) expected_later_retries: usize,
}

/// A person who may rerun only the nodes a member's narrowed retry selects.
pub(crate) struct NodeLimitedMemberRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the whole job and the unfinished nodes are each refused; empty when queued.
    pub(crate) expected_refusals: [&'static str; 2],
}

/// A whole-job retry of a member inside a group run that reruns an earlier one.
pub(crate) struct RerunGroupMemberRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_selection: &'static [&'static str],
}

/// A person's retry of a failed member whose failure made another, ended member skip nodes.
pub(crate) struct ResumedMemberRetryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the retried member's next attempt ends.
    pub(crate) upstream: (
        dagnet_server::runs::models::NodeOutcome,
        dagnet_server::runs::models::RunOutcome,
    ),
    /// The nodes the blocked member's next attempt skips, with their causes.
    pub(crate) expected_skipped: &'static [(&'static str, &'static str)],
    /// The group's status and reason code once it ends.
    pub(crate) expected_group: (
        dagnet_server::groups::models::RunStatus,
        Option<dagnet_server::runs::models::RunReasonCode>,
    ),
}

/// A person who may retry the failed member but not a member its failure blocked.
pub(crate) struct ResumeDenialTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_refusal: &'static str,
}

pub(crate) struct GroupRootFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each member job, its node and the jobs it waits for; a downstream member skips when one of those fails.
    pub(crate) jobs: &'static [(&'static str, &'static str, &'static [&'static str])],
    pub(crate) failing: &'static [&'static str],
    /// The member runs that start: the rest are skipped without running.
    pub(crate) claims: usize,
    /// Job, node, blocked jobs and blocked nodes of each root failure, in the order the event lists them.
    pub(crate) expected_root_failures: Vec<(
        &'static str,
        &'static str,
        Vec<&'static str>,
        Vec<&'static str>,
    )>,
    /// The group run's `run_failed` events: one for a group run that ends failed.
    pub(crate) expected_alerts: usize,
}

/// A request: its kind, its job, its own `warehouse` setting, and the build warehouse its version publishes.
pub(crate) type WarehouseRequest = (
    dagnet_server::runs::models::RunKind,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
);

/// Requests, each read with the connection its own version published, and the warehouses a run lists for them.
pub(crate) struct RunWarehousesTestCase {
    pub(crate) description: &'static str,
    pub(crate) requests: &'static [WarehouseRequest],
    /// Whether the versions' adapter has session warehouses; one without publishes none.
    pub(crate) session_warehouses: bool,
    /// Each warehouse listed: its job, the warehouse, the target's name for it and what set it.
    pub(crate) expected_warehouses: &'static [(
        Option<&'static str>,
        &'static str,
        Option<&'static str>,
        crate::snapshots::models::WarehouseOrigin,
    )],
}

pub(crate) struct DatabaseFileClaimTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_claim_order: [u128; 4],
}

pub(crate) struct GroupDatabaseFileTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_claimed_together: usize,
    pub(crate) expected_jobs: BTreeSet<&'static str>,
}

/// Listings of four runs on one backend, run 3's row unreadable: the run numbers listed and marked, newest first unless the queue.
pub(crate) struct UnreadableRunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_newest: (Vec<u128>, Vec<u128>),
    pub(crate) expected_window_of_two: (Vec<u128>, Vec<u128>),
    pub(crate) expected_queue: (Vec<u128>, Vec<u128>),
    /// The newest run after the marker's queue time and ID.
    pub(crate) expected_after_marker: Vec<u128>,
    pub(crate) expected_error: &'static str,
}

/// A run whose stored request sets every field its listing reads, beside thousands of selected nodes: how many copies of the request the listing reads, and those fields as the run lists them.
pub(crate) struct ListedRequestTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_request_reads: usize,
    pub(crate) expected_listed: serde_json::Value,
}

/// Three queued runs on one backend, the first in claim order unreadable: the queue as listed, the runs claimed in order, and how the unreadable one ends.
pub(crate) struct UnreadableQueuedRunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_queue: (Vec<u128>, Vec<u128>),
    /// Each of four claim calls in turn: the run it claimed, or none.
    pub(crate) expected_claims: Vec<Option<u128>>,
    pub(crate) expected_status: &'static str,
    pub(crate) expected_reason: &'static str,
    pub(crate) expected_reason_code: Option<RunReasonCode>,
}

/// Three queued runs on SQLite and, first in claim order, a copy of the first stored under a run ID that doesn't parse: the runs claimed in order, and the run IDs left queued.
pub(crate) struct UnaddressableQueuedRunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each of four claim calls in turn: the run it claimed, or none.
    pub(crate) expected_claims: Vec<Option<u128>>,
    pub(crate) expected_queued: Vec<&'static str>,
}

/// A running group whose first member's stored record is unreadable, beside an unrelated ad hoc run, with its dependant's policy on a failed dependency: the runs claimed, the nodes the dependant's execution skips when it is claimed, and each member's and the group's job, status and reason once the group has finished.
pub(crate) struct UnreadableGroupMemberTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group's `dependency_failure` document: the dependant's policy unless `partial`.
    pub(crate) dependency_failure: serde_json::Value,
    pub(crate) expected_claimed: BTreeSet<&'static str>,
    /// For each claim of the dependant, the nodes its execution skips and why.
    pub(crate) expected_skipped_nodes: Vec<BTreeMap<&'static str, &'static str>>,
    pub(crate) expected_ended: Vec<(&'static str, &'static str, &'static str)>,
}

/// A running group member whose stored record becomes unreadable, then the group or the member itself is cancelled: whether the cancel reached the member, its status, and the group's status once the group has finished.
pub(crate) struct UnreadableCancelTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) cancel_group: bool,
    pub(crate) expected_cancel: (bool, &'static str, &'static str),
}

/// A member its skip policy ended without running once the load it waits for failed, and a person's retry of the load, which succeeds.
pub(crate) struct SkippedMemberResumeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the load's first attempt ends: its nodes' outcome and its own.
    pub(crate) upstream_failure: (
        dagnet_server::runs::models::NodeOutcome,
        dagnet_server::runs::models::RunOutcome,
    ),
    /// Whether the skipped member runs again, then the group's status and reason code once it ends.
    pub(crate) expected_outcome: (
        bool,
        dagnet_server::groups::models::RunStatus,
        Option<dagnet_server::runs::models::RunReasonCode>,
    ),
}

/// A node of a member, as (node, outcome, the node it was skipped because of, its message).
pub(crate) type ChainNode = (
    &'static str,
    dagnet_server::runs::models::NodeOutcome,
    Option<&'static str>,
    Option<&'static str>,
);

/// A member that reads nodes other members did not build, and what its build, told how they ended, skips.
pub(crate) struct SkipRootsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The DuckShop orchestration case.
    pub(crate) case: &'static str,
    /// How chain_job's nodes end, and how chain_job ends.
    pub(crate) chain: (
        &'static [ChainNode],
        dagnet_server::runs::models::RunOutcome,
    ),
    /// What orders_job's worker skips, as (node, root).
    pub(crate) expected_skipped: &'static [(&'static str, &'static str)],
    /// The roots made on purpose among the upstream outcomes orders_job's worker is told.
    pub(crate) expected_intended: &'static [&'static str],
    /// What orders_job's build records of holding orders back: the root's member, why, and the chain from the root to orders.
    pub(crate) expected_held_back: Option<(
        &'static str,
        dagnet_server::group_outcomes::models::HeldBackKind,
        &'static [&'static str],
    )>,
    /// How orders_job ends once its worker runs as told.
    pub(crate) expected_orders: dagnet_server::groups::models::RunStatus,
}

pub(crate) struct StartByTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What started the group run.
    pub(crate) origin: RunOrigin,
    /// Whether it is rerun once before its members are claimed: `Some(true)` by its automatic retry, `Some(false)` by a person.
    pub(crate) rerun: Option<bool>,
    /// The retries of marts_job inside the group run before members are claimed, each after the attempt before it failed: `true` for an automatic retry, `false` for a person's.
    pub(crate) member_rerun: &'static [bool],
    /// How long before now the group run was due: its tick's time, or when it was queued.
    pub(crate) due_minutes_ago: i64,
    /// marts_job's `start_by`, this many minutes from now, written in UTC.
    pub(crate) start_by_minutes_from_now: i64,
    /// The members claimable while staging_job, which marts_job reads from, has not ended, sorted.
    pub(crate) expected_claimed: Vec<&'static str>,
}

/// How the first run to start `orders` ended: what its worker reported itself, then what the scheduler recorded under each event key.
pub(crate) type LostRunEnding =
    fn(&crate::runs::models::RunClaim) -> (Vec<RunChange>, Vec<(&'static str, RunChange)>);

/// A run that started `orders` and ended as `ending`, and the takeover a later run writing `orders` gets.
pub(crate) struct TakeoverTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) ending: LostRunEnding,
    /// The nodes other runs build cleanly, one run each, before the later run claims `orders`.
    pub(crate) rebuilt: &'static [&'static str],
    /// The takeover's warehouse user and untagged statements; `None` when there is none.
    pub(crate) expected_takeover: Option<(&'static str, u32)>,
    /// The code the ended run's `orders` failed with, if any.
    pub(crate) expected_error_code: Option<&'static str>,
}

/// A lost run whose worker reported a warehouse deadline this many seconds from now, or none, and the server's `stale_claim_timeout`.
pub(crate) struct ClearsAtTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) warehouse_deadline_in: Option<i64>,
    pub(crate) stale_claim_timeout: &'static str,
    /// Whether the block clears relative to the warehouse deadline rather than to when the scheduler ended the run.
    pub(crate) expected_from_deadline: bool,
    /// How many seconds after that the block clears.
    pub(crate) expected_seconds_after: i64,
}

/// A person confirming the statements of a run that started `orders` and ended as `ending` stopped, and the refusal.
pub(crate) struct RefusedConfirmationTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) ending: LostRunEnding,
    pub(crate) rebuilt: &'static [&'static str],
    /// Who asks: the administrator or the view-only person.
    pub(crate) confirmer: fn(&crate::authorization::tests::test_types::RoleFixture) -> uuid::Uuid,
    pub(crate) reason: &'static str,
    /// The refusal, without a denial's decision ID.
    pub(crate) expected_refusal: &'static str,
}

/// The administrator confirming a lost run's statements stopped, and the nodes that clears.
pub(crate) struct ConfirmStoppedTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_cleared: &'static [&'static str],
}

/// A run waiting for `orders` while a run that started it holds it, until that run ends as `ending`.
pub(crate) struct GrantedTakeoverTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) ending: LostRunEnding,
    /// What the waiting run waits for while the holder holds it.
    pub(crate) expected_while_held: &'static [&'static str],
    /// The takeover the heartbeat granting `orders` names: its warehouse user and untagged statements.
    pub(crate) expected_takeover: Option<(&'static str, u32)>,
}

/// One step's store statements, the node definitions it decoded outside the shared whole-snapshot decode, and the longest any of its writers held the writer lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepCost {
    pub(crate) statements: usize,
    pub(crate) decoded: usize,
    pub(crate) hold: std::time::Duration,
}

/// A group run under way: the store's location, the group run, the scheduler's lease and the person who acts on it.
pub(crate) struct Started {
    pub(crate) location: Uuid,
    pub(crate) group: Uuid,
    pub(crate) lease: dagnet_control::scheduler::models::SchedulerLease,
    pub(crate) person: (dagnet_auth::credentials::models::AuditContext, Uuid),
}

/// Two publications of the same models, with short and with long SQL, on one backend.
pub(crate) struct PublicationBytesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Models in each publication.
    pub(crate) nodes: usize,
    /// Each model's SQL length in the small and the bulky publication.
    pub(crate) sql_bytes: (usize, usize),
    /// Whether each publication reads back whole, and whether the bulky one issues more statements.
    pub(crate) expected_whole_and_split: (bool, bool, bool),
}

/// The steps measured on a group of 50 nodes and one of 5,000, and how long any of them may hold the writer lock.
pub(crate) struct CostBudgetTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_steps: &'static [&'static str],
    pub(crate) expected_hold_within: std::time::Duration,
}

/// A worker that reports two batches of node results, of `batches` changes each, for one member run.
pub(crate) struct BatchTurnCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) batches: (usize, usize),
    /// Whether every node the batch names is stored with its result.
    pub(crate) expected_stored: bool,
    /// How many changes of the same batch, sent again, are new.
    pub(crate) expected_new_on_retry: usize,
    /// Whether a batch longer than one writer turn stores its changes with strictly later times in order while the store's clock stands still.
    pub(crate) expected_ordered: bool,
}

/// The statements each writer turn of one batch issues on average, whether its nodes are stored, and how many of its changes are new when it is sent again.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BatchTurnCost {
    pub(crate) statements_per_turn: usize,
    pub(crate) stored: bool,
    pub(crate) new_on_retry: usize,
}

/// A group of `members` jobs after one seed job, each skipped when the seed fails, ended either by cancelling the group or by failing the seed.
pub(crate) struct MemberTurnCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) members: (usize, usize),
    /// Whether the scheduler's next pass ends every member the measured turn left, after each step.
    pub(crate) expected_every_member_ended: bool,
}

/// One scheduler writer turn that ends a group's members: its statements and the rows they returned, and whether the scheduler's next pass ended every member that was left.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MemberTurnCost {
    pub(crate) statements: usize,
    pub(crate) rows: usize,
    pub(crate) every_member_ended: bool,
}

/// A group whose seed member ends as `seed`, then whose wide member runs every one of its nodes `wide_runs` times: once after a seed that succeeded, never after one that failed, when the group skips it.
pub(crate) struct GroupFinishCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The seed member's node outcome and run outcome.
    pub(crate) seed: (NodeOutcome, RunOutcome),
    pub(crate) wide_runs: usize,
    pub(crate) expected_group: RunStatus,
    /// The status every node of the wide member ends with.
    pub(crate) expected_wide_status: &'static str,
    /// How many times the SQLite VM steps of its costliest writer turn, and PostgreSQL's median writer hold, may grow from 50 nodes to 5,000, 100 times as many: linear work grows about 100 times.
    pub(crate) expected_most_step_growth: u64,
    /// How many times the group ends at each width, alternating widths; PostgreSQL's median writer hold is judged, so one slow round on a busy machine does not fail it.
    pub(crate) rounds: usize,
}

/// What an ended group run stores of its nodes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GroupFinishSummary {
    pub(crate) status: RunStatus,
    /// Each group node's status, by node.
    pub(crate) statuses: Vec<(String, String)>,
    pub(crate) counts: BTreeMap<String, i64>,
    /// Whether each group node holds its member node's outcome, rows, error code and skip cause.
    pub(crate) copies_members: bool,
    /// The group nodes without a stored finish or an end time.
    pub(crate) unfinished: usize,
    /// The error text and phase the group's `wide_0001` node reads from its stored finish.
    pub(crate) failure: (Option<String>, Option<String>),
    /// Whether each group node's stored finish is the event of its own node, and its last change that event.
    pub(crate) own_events: bool,
    /// Whether the group run's events are numbered 0, 1, 2 and on in the order they were stored.
    pub(crate) sequences_in_order: bool,
}

/// How a wide group ended: its status, the statements and time the scheduler took to end it, and its wide member's counts and how many of its nodes were skipped with their cause, end time and stored finish.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct WideGroupEnd {
    pub(crate) status: RunStatus,
    pub(crate) statements: usize,
    /// The statements and SQLite VM steps of the costliest writer turn that ended it; PostgreSQL counts no steps.
    pub(crate) writer_turn: (usize, u64),
    /// The longest a writer that ended it held the lock.
    pub(crate) writer_held: std::time::Duration,
    /// The most CPU time the process used while a writer that ended it held the lock; `None` where the platform reports none.
    pub(crate) writer_cpu: Option<std::time::Duration>,
    pub(crate) wide_counts: BTreeMap<String, i64>,
    pub(crate) recorded_skips: usize,
}

/// A group whose node the scheduler is asked to finish after it already ended, and the refusal that leaves the group as it was.
pub(crate) struct FinishedGroupNodeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_refusal: &'static str,
    pub(crate) expected_group: RunStatus,
    pub(crate) expected_statuses: Vec<(String, String)>,
}

/// A group cancelled while its wide member runs, having reported `reports`: whether the scheduler asks that member to cancel, and what the group stores once it ends.
pub(crate) struct GroupCancelTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) reports: Vec<RunChange>,
    pub(crate) expected_summary: GroupFinishSummary,
    /// Whether the scheduler asks the running member to cancel once its group is cancelled.
    pub(crate) expected_member_asked: bool,
}

/// A group whose wide member reports `reports` before it ends, and what the group stores once it ends.
pub(crate) struct GroupFinishRowsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) reports: Vec<RunChange>,
    pub(crate) expected_summary: GroupFinishSummary,
}

/// One filter of the four-job group and what its run holds.
pub(crate) struct GroupFilterTestCase {
    pub(crate) description: &'static str,
    pub(crate) select: &'static [&'static str],
    pub(crate) exclude: &'static [&'static str],
    /// Each member run, by job, with the nodes it runs; `None` when the request is refused.
    pub(crate) expected_members: Option<&'static [(&'static str, &'static [&'static str])]>,
    /// The refusal's message; `None` when the request is accepted.
    pub(crate) expected_refusal: Option<&'static str>,
}

/// A filtered run of the four-job group on one store, and the jobs each round of it claims.
pub(crate) struct GroupFilterOrderTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) select: &'static [&'static str],
    /// The jobs each round claims together, in order.
    pub(crate) expected_rounds: &'static [&'static [&'static str]],
    pub(crate) expected_status: dagnet_server::groups::models::RunStatus,
}

/// The four-job group failing at job_b on one store, then its failures rerun as a filter of the group.
pub(crate) struct GroupFailuresRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// The jobs each round of the full run claims, job_b failing.
    pub(crate) expected_failed_rounds: &'static [&'static [&'static str]],
    /// Each member of the rerun, with the nodes it runs.
    pub(crate) expected_members: &'static [(&'static str, &'static [&'static str])],
    /// The jobs each round of the rerun claims.
    pub(crate) expected_rerun_rounds: &'static [&'static [&'static str]],
    /// The failed run's status and the rerun's.
    pub(crate) expected_statuses: (
        dagnet_server::groups::models::RunStatus,
        dagnet_server::groups::models::RunStatus,
    ),
}

/// A rerun of a run that failed only a singular audit, as a run of the group filtered to what didn't succeed, on one store.
pub(crate) struct GroupAuditRerunTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// The job or group the source run runs, and its member that fails the audit.
    pub(crate) source: (&'static str, &'static str),
    /// How that member's nodes end, and the model the audit failed attached to, if any.
    pub(crate) failed_audit: (
        dagnet_server::runs::models::NodeOutcome,
        Option<&'static str>,
    ),
    /// The rerun's filter, `{failed}` standing for the source run's ID.
    pub(crate) rerun_select: &'static str,
    /// The members the rerun holds and the keys each runs; none when it is refused.
    pub(crate) expected_members: Option<&'static [(&'static str, &'static [&'static str])]>,
    /// Why the rerun is refused, `{failed}` standing for the source run's ID.
    pub(crate) expected_refusal: Option<&'static str>,
}

/// A group run whose filter names a past run of the group, on one store: linked as its rerun only when that run ended and holds every node of the new one.
pub(crate) struct GroupRerunLinkTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// The source run's own filter.
    pub(crate) source_select: &'static [&'static str],
    /// Whether the source run runs to its end before the new run is requested.
    pub(crate) source_ended: bool,
    /// The selectors besides `run:<source>` the new run adds.
    pub(crate) also_select: &'static [&'static str],
    /// The new run's origin and the run it reruns, `true` for the source.
    pub(crate) expected_link: (dagnet_server::runs::models::RunOrigin, bool),
}

pub(crate) struct GroupAuditSkipTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The members each round of the rerun starts, in order.
    pub(crate) expected_rounds: &'static [&'static [&'static str]],
    pub(crate) expected_status: RunStatus,
    /// Whether the rerun from failure selects the failed node, and how many member audits it holds.
    pub(crate) expected_from_failure: (bool, usize),
}

/// One size of the scenario, the `SQLBUILD_TEST_LOAD_GATE` value that runs it, and its limits.
#[derive(Debug)]
pub(crate) struct LoadGateTestCase {
    pub(crate) description: &'static str,
    pub(crate) gate: &'static str,
    pub(crate) scenario: crate::runs::tests::load_gate_test_types::LoadScenario,
    /// The slowest `/api/health` answer allowed while the group runs.
    pub(crate) expected_slowest_health_ms_at_most: u64,
    /// How long after its last member ends the group may take to end.
    pub(crate) expected_finalised_ms_at_most: u64,
    /// The restarted location's sync: the record hashes the server held, the records it sent and removed, and the builds mirrored after it.
    pub(crate) expected_history: (u64, u64, u64, u64),
}

pub(crate) struct RecallHistoryGateTestCase {
    pub(crate) description: &'static str,
    pub(crate) gate: &'static str,
    pub(crate) runs: usize,
    pub(crate) rows_per_invocation: usize,
    pub(crate) expected_listed: usize,
    /// The longest the whole listing may take on the seeded store.
    pub(crate) expected_listing_ms_at_most: u128,
}

pub(crate) struct LoadCancelTestCase {
    pub(crate) description: &'static str,
    pub(crate) gate: &'static str,
    pub(crate) scenario: crate::runs::tests::load_gate_test_types::LoadScenario,
    /// The slowest `/api/health` answer allowed while the group runs and winds down.
    pub(crate) expected_slowest_health_ms_at_most: u64,
    /// How long after the person's cancel the group may take to end: running workers see it at their next heartbeat, 10 s apart.
    pub(crate) expected_settled_ms_at_most: u64,
}

/// A recorded command and its settings, and how a run read shows them to a reader with or without view.sql.
#[derive(Debug)]
pub(crate) struct WithheldVarsTestCase {
    pub(crate) description: &'static str,
    /// Whether the reader holds view.sql on every current node of the target.
    pub(crate) values: bool,
    pub(crate) command: &'static [&'static str],
    pub(crate) settings: serde_json::Value,
    pub(crate) expected_command: &'static [&'static str],
    pub(crate) expected_settings: serde_json::Value,
    pub(crate) expected_variables: serde_json::Value,
}

/// A group run whose staging_job may start no earlier than a time of day.
pub(crate) struct NotBeforeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What started the group run.
    pub(crate) origin: RunOrigin,
    /// Whether it is rerun once before its members are claimed: `Some(true)` by its automatic retry, `Some(false)` by a person.
    pub(crate) rerun: Option<bool>,
    /// How long before now the group run was due: its tick's time, or when it was queued.
    pub(crate) due_minutes_ago: i64,
    /// staging_job's `not_before`, this many minutes from now, written in UTC.
    pub(crate) not_before_minutes_from_now: i64,
    /// The members claimable now, sorted; marts_job and inventory_job read from staging_job and wait for it.
    pub(crate) expected_claimed: Vec<&'static str>,
    /// When staging_job still waits: the range of hours from now its wait is due in.
    pub(crate) expected_due_in_hours: Option<(i64, i64)>,
}

/// A group run whose marts_job may start no earlier than a time of day still ahead, after staging_job, which it reads from, ends.
pub(crate) struct NotBeforeUpstreamTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How staging_job ends.
    pub(crate) staging: (NodeOutcome, RunOutcome),
    /// The members claimable once it has, sorted.
    pub(crate) expected_claimed: Vec<&'static str>,
}

/// A group whose member `member` is given `value` as `setting` in the published document.
pub(crate) struct MemberSettingTestCase {
    pub(crate) description: &'static str,
    pub(crate) setting: &'static str,
    pub(crate) member: &'static str,
    pub(crate) value: serde_json::Value,
    pub(crate) expected_published: bool,
}

/// A group run whose orders_job excludes products_job, which fails, from its waits.
pub(crate) struct NotWaitedForTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The member orders_job records it read without waiting for, and that member's status when it started.
    pub(crate) expected_not_waited_for: (&'static str, RunStatus),
}

/// A person requests a run of a group of each of `members` member jobs, on a fresh store each; the larger group issues `expected_added_statements` more than the smaller.
pub(crate) struct GroupQueueCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) members: (usize, usize),
    pub(crate) expected_added_statements: usize,
}

pub(crate) struct RetryWriterCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) members: (usize, usize),
    pub(crate) expected_max_statements: usize,
    pub(crate) expected_max_hold: std::time::Duration,
}
