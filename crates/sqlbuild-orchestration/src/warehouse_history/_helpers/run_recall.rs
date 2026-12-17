//! A run's Recall rows: the scheduler invocation and its claimed worker's invocations, with fixed column lists.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};

use serde_json::{Value, json};
use sqlbuild_core::event_export::constants::INVOCATION_START_EVENT_TYPE as INVOCATION_STARTED_EVENT;
use sqlbuild_core::event_export::constants::{
    MEMBER_NEWER_VERSION_EVENT_TYPE as MEMBER_NEWER_VERSION_EVENT,
    VERSION_SKIPPED_EVENT_TYPE as VERSION_SKIPPED_EVENT,
};
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use sqlbuild_recall::records::constants::{
    ARTIFACT_DIGEST_PREFIX, AUDIT_COMPLETED_EVENT, AUDIT_EVIDENCE_KIND,
};
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::runs::constants::{
    MEMBER_RECOVERED_EVENT, MEMBER_RETRYING_EVENT, NODE_WAITS_CLEARED_EVENT, NODE_WAITS_EVENT,
    NODES_HELD_BACK_EVENT, RETRY_NARROWED_EVENT, RETRYING_EVENT, RUN_LAUNCHED_EVENT,
    SUPERSEDED_CHILD,
};
use crate::runs::main::listings::run_invocations::run_invocations;
use crate::runs::models::{RunEventRecord, RunIgnoredAuditFailure};
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use crate::store::types::Row;
use crate::warehouse_history::_helpers::audit_repeats::{audit_due, record_audit};
use crate::warehouse_history::_helpers::checks::evidence_table;
use crate::warehouse_history::constants::{BUILTIN_CHECK_ROWS, CHECK_ROWS};
use crate::warehouse_history::models::CheckEvidence;
use crate::warehouse_history::models::{RunErrorText, RunOutput, RunOutputLine};
use crate::warehouse_history::models::{RunStatementRecord, RunStatementSql};
use crate::warehouse_history::types::RunEventPage;

/// A page read every request asking for it at the same time waits on.
type SharedPage =
    Shared<BoxFuture<'static, Result<Arc<Vec<RunStatementRecord>>, Arc<ControlError>>>>;

/// A page read's identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PageKey {
    store: String,
    run_id: Uuid,
    after: i64,
    limit: u32,
}

/// A page read's place in the in-flight map, given up when the read ends, even by a panic.
struct InFlightEntry(PageKey);

impl Drop for InFlightEntry {
    fn drop(&mut self) {
        IN_FLIGHT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

/// The page reads under way.
static IN_FLIGHT: LazyLock<Mutex<HashMap<PageKey, SharedPage>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The most statements one read lists.
const PAGE_LIMIT: u32 = 5000;

/// A worker's nested invocations holding statements (`$1` its name and `/`, `$2` its name and `0`), one index probe each.
pub(crate) const NESTED_INVOCATIONS: &str = "WITH RECURSIVE nested(invocation_id) AS ( \
     SELECT MIN(invocation_id) FROM recall_events \
     WHERE invocation_id >= $1 AND invocation_id < $2 AND statement_id IS NOT NULL \
     UNION ALL \
     SELECT (SELECT MIN(e.invocation_id) FROM recall_events AS e \
     WHERE e.invocation_id > nested.invocation_id AND e.invocation_id < $2 AND e.statement_id IS NOT NULL) \
     FROM nested WHERE nested.invocation_id IS NOT NULL) \
     SELECT invocation_id FROM nested WHERE invocation_id IS NOT NULL";

/// Events whose node may be named only in their payload: older node and check events, and audit results.
const NODE_EVENTS: &str = "'run_node_started','run_node_finished','run_check_started','run_check_finished','audit_completed'";

/// A finished phase of a worker's command, such as `compiled` or `planned`.
const INVOCATION_PHASE_EVENT: &str = "invocation_phase";
/// A phase of a worker's command starting, named as it will finish.
const INVOCATION_PHASE_STARTED_EVENT: &str = "invocation_phase_started";

/// An `invocation_started` event's command, target, selection size and version columns.
const START_FIELDS: [(&str, &str); 4] = [
    ("started_command", "payload->>'command'"),
    ("started_target", "payload->>'target'"),
    ("started_selected", "payload->>'selection_count'"),
    ("started_version", "producer_version"),
];

/// The payload fields that name the node of an event in `NODE_EVENTS`, as `(column, JSON path)`.
const NODE_FIELDS: [(&str, &str); 5] = [
    ("node_key", "payload->'change'->'change'->>'node_key'"),
    ("attached_target_kind", "payload->>'attached_target_kind'"),
    ("attached_target_name", "payload->>'attached_target_name'"),
    ("attachment_kind", "payload->>'attachment_kind'"),
    ("target_name", "payload->>'target_name'"),
];

/// The Recall invocations of one run and the nodes it selected.
pub(crate) struct RunRecallScope {
    namespaces: Vec<String>,
    selection: BTreeSet<String>,
}

impl RunRecallScope {
    /// The run's scheduler and worker invocations; a worker's nested ones share its name as a prefix.
    pub(crate) fn namespaces(&self) -> &[String] {
        &self.namespaces
    }

    /// A run's invocations, for reads that authorize nothing by node.
    pub(crate) const fn of_invocations(namespaces: Vec<String>) -> Self {
        Self {
            namespaces,
            selection: BTreeSet::new(),
        }
    }
}

/// The run's transaction and scope, plus the deciding context and granted scope of a sensitive read.
pub(crate) type RunRecallRead = (
    ControlTransaction,
    RunRecallScope,
    Option<(AuditContext, PermissionScope)>,
);

/// Listing view first so unknown runs look refused, then the run, then any sensitive action on its selection.
pub(crate) async fn begin_run_recall(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, run_id): (Uuid, &str, Uuid),
    (default_role, sensitive): (DefaultRole, Option<Action>),
) -> Result<Option<RunRecallRead>, ControlError> {
    let (transaction, context) = authorize_listing(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, scope) = run_recall_scope(transaction, (location_id, target, run_id)).await?;
    let Some(scope) = scope else {
        commit(transaction).await?;
        return Ok(None);
    };
    let Some(action) = sensitive else {
        return Ok(Some((transaction, scope, None)));
    };
    let permission = PermissionScope {
        action,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes: scope.selection.clone(),
    };
    let (transaction, context) = authorize_person(
        transaction,
        (&context, credentials),
        &permission,
        default_role,
    )
    .await?;
    Ok(Some((transaction, scope, Some((context, permission)))))
}

/// A run read under listing view, and `action` when given, in the transaction that found the run.
pub(crate) async fn run_read<T>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, default_role, action): ((Uuid, &str, Uuid), DefaultRole, Option<Action>),
    read: impl AsyncFnOnce(
        ControlTransaction,
        &RunRecallScope,
    ) -> Result<(ControlTransaction, T), ControlError>,
) -> Result<Option<T>, ControlError> {
    let Some((transaction, scope, _)) =
        begin_run_recall(store, credentials, run, (default_role, action)).await?
    else {
        return Ok(None);
    };
    let (transaction, result) = read(transaction, &scope).await?;
    commit(transaction).await?;
    Ok(Some(result))
}

/// A sensitive run read, authorized for `action` each time and audited as `audit_action` in the same transaction, once per `repeat` window when given.
pub(crate) async fn sensitive_run_read<T>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, default_role, action): ((Uuid, &str, Uuid), DefaultRole, Action),
    ((audit_action, read, details), repeat): (
        (
            &str,
            impl AsyncFnOnce(
                ControlTransaction,
                &RunRecallScope,
            ) -> Result<(ControlTransaction, T), ControlError>,
            impl FnOnce(&T) -> Value,
        ),
        Option<Duration>,
    ),
) -> Result<Option<T>, ControlError> {
    let Some((transaction, scope, Some((context, permission)))) =
        begin_run_recall(store, credentials, run, (default_role, Some(action))).await?
    else {
        return Ok(None);
    };
    let (transaction, result) = read(transaction, &scope).await?;
    let key = (context.actor.as_str(), audit_action, run.2);
    let audited: bool = repeat.is_none_or(|window| audit_due(key, window));
    let transaction = if audited {
        append_audit(
            transaction,
            &context,
            (Uuid::now_v7(), audit_action),
            (
                json!(permission),
                json!(null),
                json!({"run_id": run.2, "read": details(&result)}),
            ),
        )
        .await?
    } else {
        transaction
    };
    commit(transaction).await?;
    if audited && repeat.is_some() {
        record_audit(key);
    }
    Ok(Some(result))
}

/// `None` when the run is not in this location and target.
async fn run_recall_scope(
    transaction: ControlTransaction,
    (location_id, target, run_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<RunRecallScope>), ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT selection_json FROM sqb_runs WHERE run_id=$1 AND location_id=$2 AND target=$3",
        vec![
            Parameter::Id(run_id),
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    let Some(run) = runs.first() else {
        return Ok((transaction, None));
    };
    let selection = match &run["selection_json"] {
        Value::String(text) => serde_json::from_str(text),
        other => serde_json::from_value(other.clone()),
    }
    .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, namespaces) = run_invocations(transaction, run_id).await?;
    Ok((
        transaction,
        Some(RunRecallScope {
            namespaces,
            selection,
        }),
    ))
}

/// The audit failures the run and its current group members let through, run by run in occurrence order.
pub(crate) async fn ignored_audits_in(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<RunIgnoredAuditFailure>), ControlError> {
    let (mut transaction, runs) = query(
        transaction,
        &format!(
            "SELECT r.run_id, r.job_key FROM sqb_runs r \
         WHERE r.run_id=$1 OR (r.parent_run_id=$1 AND NOT {SUPERSEDED_CHILD}) ORDER BY r.run_id"
        ),
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let mut failures: Vec<RunIgnoredAuditFailure> = Vec::new();
    for run in runs {
        let member = Uuid::parse_str(run["run_id"].as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
        let namespaces;
        (transaction, namespaces) = run_invocations(transaction, member).await?;
        let scope = RunRecallScope {
            namespaces,
            selection: BTreeSet::new(),
        };
        let (filter, parameters) = invocation_filter(&scope, 1);
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT a.occurred_at, e.payload ->> 'binding_key' AS binding_key, a.audit_name, \
                 a.attached_target_kind, a.attached_target_name, a.\"column\" AS attached_column_name, \
                 a.severity, a.violation_count \
                 FROM (SELECT * FROM audit_results WHERE {filter} AND ignored=1) a \
                 JOIN recall_events e ON e.invocation_id=a.invocation_id AND e.event_id=a.event_id \
                 ORDER BY a.occurred_at, a.event_id"
            ),
            parameters,
        )
        .await?;
        for mut row in rows {
            row.insert("run_id".into(), run["run_id"].clone());
            row.insert("job_key".into(), run["job_key"].clone());
            failures.push(decode_row(row)?);
        }
    }
    Ok((transaction, failures))
}

pub(crate) async fn run_events_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
    (after, limit, types): RunEventPage<'_>,
) -> Result<(ControlTransaction, Vec<RunEventRecord>), ControlError> {
    let mut extra = vec![
        Parameter::Integer(after),
        Parameter::Integer(i64::from(limit.min(5000))),
    ];
    extra.extend(types.iter().cloned().map(Parameter::Text));
    recall_records(
        transaction,
        scope,
        (
            |filter: &str, next: usize| {
                format!("SELECT storage_id, event_id, invocation_id, occurred_at, event_type, severity, producer, resource_id, \
                 resource_kind, resource_name, resource_attempt_id, statement_id, error_type, error_code, duration_ms, outcome, \
                 row_count, affected_rows, CASE WHEN event_type IN ('{MEMBER_RETRYING_EVENT}','{MEMBER_RECOVERED_EVENT}','{RUN_LAUNCHED_EVENT}','{RETRYING_EVENT}','{RETRY_NARROWED_EVENT}','{VERSION_SKIPPED_EVENT}','{MEMBER_NEWER_VERSION_EVENT}') \
                 THEN payload END AS member_payload, \
                 CASE WHEN event_type='{MEMBER_RETRYING_EVENT}' THEN (SELECT p.name FROM sqb_principals p \
                 WHERE 'principal:' || CAST(p.principal_id AS TEXT)=payload->'member'->>'requested_by') END AS requester_name, \
                 CASE WHEN event_type IN ('{NODE_WAITS_EVENT}','{NODE_WAITS_CLEARED_EVENT}') THEN payload END AS waits_payload, \
                 CASE WHEN event_type='{NODES_HELD_BACK_EVENT}' THEN payload END AS held_back_payload, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN payload->>'audit_name' END AS check_name, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN payload->>'attached_column_name' END AS check_column, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN payload->>'binding_key' END AS check_binding_key, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN payload->>'result_id' END AS check_result_id, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN CAST(payload->>'violation_count' AS BIGINT) END AS check_rows, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN payload->>'audit_definition_name' END AS check_definition, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' AND payload->>'sample_digest' IS NOT NULL \
                 THEN CAST(payload->>'evidence_count' AS BIGINT) END AS check_evidence_rows, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN CAST(payload->>'ignored' AS TEXT) END AS check_ignored, \
                 CASE WHEN event_type='{AUDIT_COMPLETED_EVENT}' THEN payload->>'not_run_reason' END AS not_run_reason, \
                 CASE WHEN event_type IN ('{INVOCATION_PHASE_EVENT}','{INVOCATION_PHASE_STARTED_EVENT}') THEN payload->>'phase' END AS phase, \
                 CASE WHEN event_type='{INVOCATION_PHASE_EVENT}' THEN CAST(payload->>'count' AS BIGINT) END AS phase_count, \
                 CASE WHEN event_type='{INVOCATION_PHASE_EVENT}' THEN payload->>'name' END AS phase_name, \
                 CASE WHEN event_type='{INVOCATION_PHASE_EVENT}' THEN payload->>'detail' END AS phase_detail, \
                 CASE WHEN event_type IN ('operation_completed','operation_failed') AND payload->>'hook_phase' IN ('pre_run','post_run') \
                 THEN (payload->>'hook_phase') || '[' || (payload->>'hook_index') || '] ' || COALESCE(payload->>'hook_name','inline_sql') END AS hook_label, \
                 {}, {} FROM events WHERE {filter} AND storage_id>${next}{} ORDER BY storage_id LIMIT ${}", node_columns(), start_columns(), type_filter(types.len(), next + 2), next + 1)
            },
            extra,
        ),
        |row: &mut Row| {
            let payload = row.remove("member_payload").unwrap_or(Value::Null);
            let requester = row.remove("requester_name").unwrap_or(Value::Null);
            if let Some(waits) = event_payload(&row.remove("waits_payload").unwrap_or(Value::Null))? {
                row.insert("node_waits".into(), waits["waits"].clone());
            }
            if let Some(held) = event_payload(&row.remove("held_back_payload").unwrap_or(Value::Null))? {
                row.insert("held_back".into(), held["change"]["change"]["held_back"].clone());
            }
            let launched = row.get("event_type").and_then(Value::as_str) == Some(RUN_LAUNCHED_EVENT);
            let started: Option<String> = start_message(row);
            for (column, _) in START_FIELDS {
                row.remove(column);
            }
            if let Some(ignored) = row.remove("check_ignored")
                && matches!(ignored.as_str(), Some("true" | "1"))
            {
                row.insert("check_ignored".into(), Value::Bool(true));
            }
            let definition = row.remove("check_definition");
            if let Some(rows) = row.get("check_rows").and_then(Value::as_i64) {
                let are = check_rows_are(definition.as_ref().and_then(Value::as_str), rows);
                row.insert("check_rows_are".into(), Value::String(are.into()));
            }
            let not_run_reason: Option<String> = row
                .remove("not_run_reason")
                .and_then(|reason| reason.as_str().map(str::to_owned));
            let hook = row.remove("hook_label").and_then(|label| label.as_str().map(str::to_owned));
            let message = if launched {
                launch_message(&payload)?
            } else {
                started
                    .or(hook)
                    .or(not_run_reason)
                    .or(member_message(&payload, requester.as_str())?)
            };
            if let Some(message) = message {
                row.insert("message".into(), Value::String(message));
            }
            let node = node_of(row);
            for (column, _) in NODE_FIELDS {
                row.remove(column);
            }
            if let Some((kind, name)) = node {
                row.insert("resource_kind".into(), Value::String(kind));
                row.insert("resource_name".into(), Value::String(name));
            }
            Ok(())
        },
    )
    .await
}

/// What `rows` of a check's results are: its definition's own words for a built-in check, else failing rows.
fn check_rows_are(definition: Option<&str>, rows: i64) -> &'static str {
    let (one, many) = BUILTIN_CHECK_ROWS
        .iter()
        .find(|(name, _)| Some(*name) == definition)
        .map_or(CHECK_ROWS, |(_, words)| *words);
    if rows == 1 { one } else { many }
}

/// ` AND event_type IN ($first, …)` for `count` types from parameter `first`; nothing when no types are asked for.
fn type_filter(count: usize, first: usize) -> String {
    if count == 0 {
        return String::new();
    }
    let places: Vec<String> = (first..first + count).map(|n| format!("${n}")).collect();
    format!(" AND event_type IN ({})", places.join(","))
}

/// One recall read: `sql(filter, first extra parameter)` over the run's invocations, each row adjusted then decoded.
async fn recall_records<T: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
    (sql, extra): (impl FnOnce(&str, usize) -> String, Vec<Parameter>),
    mut adjust: impl FnMut(&mut Row) -> Result<(), ControlError>,
) -> Result<(ControlTransaction, Vec<T>), ControlError> {
    let (filter, mut parameters) = invocation_filter(scope, 1);
    let next = parameters.len() + 1;
    parameters.extend(extra);
    let (transaction, rows) = query(transaction, &sql(&filter, next), parameters).await?;
    let records = rows
        .into_iter()
        .map(|mut row| {
            adjust(&mut row)?;
            decode_row(row)
        })
        .collect::<Result<_, _>>()?;
    Ok((transaction, records))
}

/// Selects only the node's identity from the payload of an event without resource columns.
fn node_columns() -> String {
    NODE_FIELDS
        .iter()
        .map(|(column, path)| {
            format!("CASE WHEN resource_name IS NULL AND event_type IN ({NODE_EVENTS}) THEN {path} END AS {column}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `(kind, name)` an event is about, from its `NODE_FIELDS`: a change's node key, else an audit's target.
pub(crate) fn node_of(row: &Row) -> Option<(String, String)> {
    let text = |column: &str| {
        row.get(column)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    if let Some(key) = text("node_key") {
        let (kind, name) = key.split_once(':')?;
        return Some((kind.into(), name.into()));
    }
    let (kind, name) = match (text("attached_target_kind"), text("attached_target_name")) {
        (Some(kind), Some(name)) => (kind, name),
        _ => (text("attachment_kind")?, text("target_name")?),
    };
    Some((kind.into(), name.into()))
}

/// What started an invocation, read only from an `invocation_started` event's payload and version.
fn start_columns() -> String {
    START_FIELDS
        .iter()
        .map(|(column, value)| {
            format!(
                "CASE WHEN event_type='{INVOCATION_STARTED_EVENT}' THEN {value} END AS {column}"
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// An invocation's command, target, selection and version, such as `sqb build · target uat · 93 selected · SQLBuild 0.259.0`.
pub(crate) fn start_message(row: &Row) -> Option<String> {
    let [command, target, selected, version] =
        START_FIELDS.map(|(column, _)| row.get(column).and_then(shown));
    let command = command?;
    let parts: Vec<String> = [
        Some(format!("sqb {command}")),
        target.map(|target| format!("target {target}")),
        selected.map(|count| format!("{count} selected")),
        version.map(|version| format!("SQLBuild {version}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    Some(parts.join(" · "))
}

/// A text or number column as text; `None` when null or empty.
fn shown(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The scheduler's summary of a retry on its run, or of a member retry or recovery on its group run, from its own payload.
fn member_message(
    payload: &Value,
    requester: Option<&str>,
) -> Result<Option<String>, ControlError> {
    Ok(event_payload(payload)?.as_ref().and_then(|payload| {
        member_summary(payload, requester)
            .or_else(|| retry_summary(payload))
            .or_else(|| version_summary(payload))
    }))
}

/// The summary a group member's version payload names: a version it passed over and why, or the newer version it started on.
fn version_summary(payload: &Value) -> Option<String> {
    let version = payload.get("version")?;
    let job_key = version.get("job_key")?.as_str()?;
    if let Some(skipped) = version.get("skipped") {
        let generation = skipped.get("generation")?.as_i64()?;
        let message = skipped.get("message")?.as_str()?;
        return Some(format!(
            "{job_key} skipped version {generation}, which {message}"
        ));
    }
    let generation = version.get("generation")?.as_i64()?;
    let group = version.get("group_generation")?.as_i64()?;
    Some(format!(
        "{job_key} starts on version {generation}, newer than the job group's version {group}"
    ))
}

/// The summary a run's retry payload names: the nodes that failed and when they build again, or the nodes a person's rerun took over.
fn retry_summary(payload: &Value) -> Option<String> {
    let names = |value: &Value| -> Option<String> {
        let nodes: Vec<&str> = value.as_array()?.iter().filter_map(Value::as_str).collect();
        match nodes.as_slice() {
            [] => None,
            [one] => Some((*one).to_owned()),
            [first, second] => Some(format!("{first} and {second}")),
            [first, rest @ ..] => Some(format!("{first} and {} more", rest.len())),
        }
    };
    if let Some(rerun) = payload.get("rerun_run_id").and_then(Value::as_str) {
        let nodes = names(payload.get("nodes")?)?;
        return Some(format!("Rerun {rerun} builds {nodes} instead"));
    }
    let retry = payload.get("retry")?;
    let failed = names(retry.get("failed")?)?;
    let attempt = retry.get("attempt")?.as_u64()?;
    let attempts = retry.get("attempts")?.as_u64()?;
    let delay = retry
        .get("delay_seconds")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let when = if delay == 0 {
        "now".to_owned()
    } else {
        format!("in {}", delay_text(delay))
    };
    Some(format!(
        "{failed} failed, retrying {when} (attempt {attempt} of {attempts})"
    ))
}

/// What a launch started: the container it names, or a worker running as a local process.
fn launch_message(payload: &Value) -> Result<Option<String>, ControlError> {
    let Some(payload) = event_payload(payload)? else {
        return Ok(None);
    };
    let container = payload["change"]["change"]["container_id"].as_str();
    Ok(Some(
        match container {
            Some(_) => "Container started",
            None => "Worker started (local process)",
        }
        .to_owned(),
    ))
}

/// An event payload as JSON, which SQLite stores as text.
fn event_payload(payload: &Value) -> Result<Option<Value>, ControlError> {
    Ok(match payload {
        Value::String(text) => Some(
            serde_json::from_str(text)
                .map_err(|error| ControlError::Invalid(format!("run event payload: {error}")))?,
        ),
        Value::Null => None,
        other => Some(other.clone()),
    })
}

/// The summary a member retry or recovery payload names, when it names a member; a person's retry names them by `requester`, their current name, else by their actor.
fn member_summary(payload: &Value, requester: Option<&str>) -> Option<String> {
    let member = payload.get("member")?;
    let job_key = member.get("job_key")?.as_str()?;
    let attempt = member.get("attempt")?.as_u64()?;
    if let Some(actor) = member.get("requested_by").and_then(Value::as_str) {
        let person = requester.unwrap_or(actor);
        if let Some(upstream) = member.get("resumes_after").and_then(Value::as_str) {
            return Some(format!(
                "{job_key} resumes after {upstream}'s retry, requested by {person} (attempt {attempt})"
            ));
        }
        return Some(format!(
            "{job_key} retry requested by {person} (attempt {attempt})"
        ));
    }
    let Some(attempts) = member.get("attempts").and_then(Value::as_u64) else {
        return Some(format!("{job_key} succeeded on attempt {attempt}"));
    };
    let delay = member
        .get("delay_seconds")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let when = if delay == 0 {
        "now".to_owned()
    } else {
        format!("in {}", delay_text(delay))
    };
    Some(format!(
        "{job_key} failed, retrying {when} (attempt {attempt} of {attempts})"
    ))
}

/// A retry delay as people read it, such as `45 s`, `15 min` or `1 h 30 min`.
fn delay_text(seconds: u64) -> String {
    let (hours, minutes, rest) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    match (hours, minutes, rest) {
        (0, 0, rest) => format!("{rest} s"),
        (0, minutes, 0) => format!("{minutes} min"),
        (0, minutes, rest) => format!("{minutes} min {rest} s"),
        (hours, 0, _) => format!("{hours} h"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    }
}

/// One check result's kept rows in this run, from its `audit_completed` event and the evidence artifact the event names; `None` when the run has no such result.
pub(crate) async fn check_evidence_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
    result_id: &str,
) -> Result<(ControlTransaction, Option<CheckEvidence>), ControlError> {
    let (filter, mut parameters) = invocation_filter(scope, 1);
    let next = parameters.len() + 1;
    parameters.push(Parameter::Text(result_id.into()));
    let (mut transaction, results) = query(
        transaction,
        &format!(
            "SELECT event_id, payload->>'binding_key' AS binding_key, payload->>'sample_digest' AS sample_digest, \
             payload->>'evidence_truncated' AS truncated, payload->>'execution_error' AS execution_error FROM events \
             WHERE {filter} AND event_type='{AUDIT_COMPLETED_EVENT}' AND payload->>'result_id'=${next} \
             ORDER BY storage_id DESC LIMIT 1"
        ),
        parameters.clone(),
    )
    .await?;
    let Some(result) = results.first() else {
        return Ok((transaction, None));
    };
    let text = |column: &str| result[column].as_str().map(str::to_owned);
    let mut kept: Option<String> = None;
    if let Some(digest) = text("sample_digest") {
        parameters[next - 1] = Parameter::Text(format!("{ARTIFACT_DIGEST_PREFIX}{digest}"));
        let artifacts;
        (transaction, artifacts) = query(
            transaction,
            &format!(
                "SELECT text FROM artifacts WHERE {filter} AND digest=${next} AND kind='{AUDIT_EVIDENCE_KIND}' LIMIT 1"
            ),
            parameters,
        )
        .await?;
        let stored = match artifacts.first() {
            Some(row) => display_text(&row["text"])?,
            None => None,
        };
        kept = Some(stored.ok_or_else(|| {
            ControlError::Schema(format!(
                "check result {result_id} names rows {digest} the run did not store"
            ))
        })?);
    }
    let (columns, rows) = evidence_table(kept.as_deref())?;
    let truncated = truncated_flag(&result["truncated"]);
    let event_id = text("event_id").unwrap_or_default();
    Ok((
        transaction,
        Some(CheckEvidence {
            event_id: Uuid::parse_str(&event_id).map_err(|_| {
                ControlError::Schema(format!("check result event ID {event_id} is not a UUID"))
            })?,
            binding_key: text("binding_key").unwrap_or_default(),
            columns,
            rows,
            truncated,
            execution_error: text("execution_error").map(|error| redact_error_text(&error)),
        }),
    ))
}

/// One artifact reference names each digest per invocation, so a statement finds its SQL by digest.
pub(crate) async fn statement_sql_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
    statement_id: &str,
) -> Result<(ControlTransaction, Option<RunStatementSql>), ControlError> {
    let (filter, mut parameters) = invocation_filter(scope, 1);
    let next = parameters.len() + 1;
    parameters.push(Parameter::Text(statement_id.into()));
    let (transaction, statements) = query(
        transaction,
        &format!(
            "SELECT sql_digest FROM recall_events WHERE {filter} AND statement_id=${next} \
             AND event_type LIKE 'statement!_%' ESCAPE '!' ORDER BY invocation_sequence, occurred_at, event_id LIMIT 1"
        ),
        parameters.clone(),
    )
    .await?;
    let Some(statement) = statements.first() else {
        return Ok((transaction, None));
    };
    parameters[next - 1] = Parameter::Text(format!(
        "sha256:{}",
        statement["sql_digest"].as_str().unwrap_or_default()
    ));
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT text FROM artifacts WHERE {filter} AND digest=${next} AND kind='sql' LIMIT 1"
        ),
        parameters,
    )
    .await?;
    let sql = rows
        .first()
        .map(|row| display_text(&row["text"]))
        .transpose()?;
    Ok((
        transaction,
        Some(RunStatementSql {
            statement_id: statement_id.into(),
            sql: sql.flatten(),
        }),
    ))
}

pub(crate) async fn run_output_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
) -> Result<(ControlTransaction, RunOutput), ControlError> {
    let (filter, parameters) = invocation_filter(scope, 1);
    let (transaction, rows) = query(transaction,
        &format!("SELECT invocation_id, sequence, stream, occurred_at, text FROM output_tail WHERE {filter} \
         ORDER BY occurred_at, invocation_id, sequence"),
        parameters.clone()).await?;
    let lines = rows
        .into_iter()
        .map(|mut row| {
            let text = display_text(&row["text"])?.unwrap_or_default();
            row.insert("text".into(), Value::String(text));
            decode_row::<RunOutputLine>(row)
        })
        .collect::<Result<_, _>>()?;
    let (transaction, failures) = query(transaction,
        &format!("SELECT invocation_id, ended_at AS occurred_at, error_type, error_message AS message FROM invocations \
         WHERE {filter} AND error_message IS NOT NULL"),
        parameters.clone()).await?;
    let (transaction, diagnostics) = query(
        transaction,
        &format!(
            "SELECT invocation_id, occurred_at, logger AS error_type, message FROM diagnostics \
         WHERE {filter} AND severity IN ('error','critical') AND message IS NOT NULL"
        ),
        parameters,
    )
    .await?;
    let mut errors: Vec<RunErrorText> = failures
        .into_iter()
        .chain(diagnostics)
        .map(decode_row)
        .collect::<Result<_, _>>()?;
    errors.sort_by(|left, right| left.occurred_at.cmp(&right.occurred_at));
    Ok((transaction, RunOutput { lines, errors }))
}

/// Exact scheduler and worker invocations, plus the worker's nested invocations as an index range.
pub(crate) fn invocation_filter(scope: &RunRecallScope, first: usize) -> (String, Vec<Parameter>) {
    let mut clauses: Vec<String> = Vec::new();
    let mut parameters: Vec<Parameter> = Vec::new();
    for namespace in &scope.namespaces {
        clauses.push(format!("invocation_id=${}", first + parameters.len()));
        parameters.push(Parameter::Text(namespace.clone()));
        if namespace.starts_with("worker/") {
            let next = first + parameters.len();
            clauses.push(format!(
                "(invocation_id>=${next} AND invocation_id<${})",
                next + 1
            ));
            parameters.push(Parameter::Text(format!("{namespace}/")));
            parameters.push(Parameter::Text(format!("{namespace}0")));
        }
    }
    (format!("({})", clauses.join(" OR ")), parameters)
}

/// Captured bytes decode lossily for display; text columns pass through.
fn display_text(value: &Value) -> Result<Option<String>, ControlError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        other => {
            let bytes: Vec<u8> = serde_json::from_value(other.clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
        }
    }
}

/// A warehouse error's SQLSTATE: the five characters in brackets, as in `002003 (42S02): ...`.
pub(crate) fn sqlstate(text: &str) -> Option<String> {
    for (start, _) in text.match_indices('(') {
        let (Some(code), Some(")")) = (
            text.get(start + 1..start + 6),
            text.get(start + 6..start + 7),
        ) else {
            continue;
        };
        if code.bytes().all(is_sqlstate_byte) {
            return Some(code.to_owned());
        }
    }
    None
}

const fn is_sqlstate_byte(byte: u8) -> bool {
    byte.is_ascii_digit() || byte.is_ascii_uppercase()
}

/// A kept-rows truncation flag as text: SQLite answers a JSON boolean as 1 or 0, PostgreSQL as text.
fn truncated_flag(flag: &Value) -> Option<String> {
    match flag {
        Value::Null => None,
        Value::String(flag) => Some(flag.clone()),
        flag => Some((flag.as_i64() == Some(1)).to_string()),
    }
}

/// The statement events of `invocations` (`$1..$n`), as the run page lists them.
fn statement_events(invocations: &str) -> String {
    format!(
        "invocation_id IN ({invocations}) AND statement_id IS NOT NULL AND event_type LIKE 'statement!_%' ESCAPE '!'"
    )
}

/// `$first, $first+1, ...` for `count` parameters.
fn placeholders(first: usize, count: usize) -> String {
    (first..first + count)
        .map(|n| format!("${n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `($first), ($first+1), ...`: `count` parameters as the rows of a `VALUES` list.
fn rows(first: usize, count: usize) -> String {
    (first..first + count)
        .map(|n| format!("(${n})"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A page read for already-authorized requests: one under way is waited out, as its snapshot may predate them, and the next shared.
pub(crate) async fn shared_run_statements(
    store: &ControlStore,
    run_id: Uuid,
    (after, limit): (i64, u32),
) -> Result<Arc<Vec<RunStatementRecord>>, Arc<ControlError>> {
    let key = PageKey {
        store: store.identity(),
        run_id,
        after,
        limit,
    };
    let earlier = IN_FLIGHT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned();
    if let Some(earlier) = earlier {
        drop(earlier.await);
    }
    let read = IN_FLIGHT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(key.clone())
        .or_insert_with(|| start_page_read(store.clone(), key))
        .clone();
    read.await
}

/// The page read in a task of its own, which finishes and leaves the in-flight map however its requests end.
fn start_page_read(store: ControlStore, key: PageKey) -> SharedPage {
    let (run_id, page) = (key.run_id, (key.after, key.limit));
    let task = tokio::spawn(async move {
        let _entry = InFlightEntry(key);
        read_page(&store, run_id, page).await
    });
    async move {
        match task.await {
            Ok(read) => read.map(Arc::new).map_err(Arc::new),
            Err(failed) => Err(Arc::new(ControlError::Worker(failed))),
        }
    }
    .boxed()
    .shared()
}

/// One page in a read transaction of its own, over the run's invocations as that transaction sees them.
async fn read_page(
    store: &ControlStore,
    run_id: Uuid,
    page: (i64, u32),
) -> Result<Vec<RunStatementRecord>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, namespaces) = run_invocations(transaction, run_id).await?;
    let scope = RunRecallScope::of_invocations(namespaces);
    let (transaction, records) = run_statements_in(transaction, &scope, page).await?;
    commit(transaction).await?;
    Ok(records)
}

/// The run's statements with events after `after`, at most `limit`, in start order, each with the cursor to read on from.
pub(crate) async fn run_statements_in(
    transaction: ControlTransaction,
    scope: &RunRecallScope,
    (after, limit): (i64, u32),
) -> Result<(ControlTransaction, Vec<RunStatementRecord>), ControlError> {
    let limit = usize::try_from(limit.clamp(1, PAGE_LIMIT)).unwrap_or(1);
    let (transaction, invocations) = invocations(transaction, scope).await?;
    if invocations.is_empty() {
        return Ok((transaction, Vec::new()));
    }
    let (transaction, (page, cursor)) = page(transaction, &invocations, (after, limit)).await?;
    if page.is_empty() {
        return Ok((transaction, Vec::new()));
    }
    let (transaction, rows) = summaries(transaction, &invocations, &page).await?;
    let records = rows
        .into_iter()
        .map(|mut row| {
            let available = row
                .get("sql_available")
                .is_some_and(|value| value.as_bool().unwrap_or_else(|| value.as_i64() == Some(1)));
            row.insert("sql_available".into(), Value::Bool(available));
            row.insert("cursor".into(), Value::from(cursor));
            decode_row(row)
        })
        .collect::<Result<_, _>>()?;
    Ok((transaction, records))
}

/// The run's invocations by name: the scheduler's and worker's, and each invocation nested in a worker's that holds statements.
async fn invocations(
    mut transaction: ControlTransaction,
    scope: &RunRecallScope,
) -> Result<(ControlTransaction, Vec<String>), ControlError> {
    let mut names: Vec<String> = scope.namespaces().to_vec();
    for namespace in scope
        .namespaces()
        .iter()
        .filter(|n| n.starts_with("worker/"))
    {
        let (next, rows) = query(
            transaction,
            NESTED_INVOCATIONS,
            vec![
                Parameter::Text(format!("{namespace}/")),
                Parameter::Text(format!("{namespace}0")),
            ],
        )
        .await?;
        transaction = next;
        names.extend(
            rows.iter()
                .filter_map(|row| row["invocation_id"].as_str().map(str::to_owned)),
        );
    }
    Ok((transaction, names))
}

/// A page's statements over `invocations` names (`$1..`), then the cursor and the limit plus one; PostgreSQL looks up each invocation by index.
pub(crate) fn page_sql(postgres: bool, invocations: usize) -> String {
    let next = invocations + 1;
    let limit = next + 1;
    if postgres {
        return format!(
            "SELECT statement_id, MIN(storage_id) AS first_new, MAX(storage_id) AS last_new \
             FROM (VALUES {}) AS invocation(id) \
             CROSS JOIN LATERAL (SELECT statement_id, storage_id FROM recall_events \
             WHERE {} AND storage_id > ${next} OFFSET 0) AS event \
             GROUP BY statement_id ORDER BY first_new LIMIT ${limit}",
            rows(1, invocations),
            statement_events("invocation.id"),
        );
    }
    format!(
        "SELECT statement_id, MIN(storage_id) AS first_new, MAX(storage_id) AS last_new FROM recall_events \
         WHERE {} AND storage_id > ${next} GROUP BY statement_id ORDER BY first_new LIMIT ${limit}",
        statement_events(&placeholders(1, invocations)),
    )
}

/// Up to `limit` statements by first event after `after`, and a cursor before the first left out's first new event, else past the last.
async fn page(
    transaction: ControlTransaction,
    invocations: &[String],
    (after, limit): (i64, usize),
) -> Result<(ControlTransaction, (Vec<String>, i64)), ControlError> {
    let mut parameters: Vec<Parameter> = invocations.iter().cloned().map(Parameter::Text).collect();
    parameters.push(Parameter::Integer(after));
    parameters.push(Parameter::Integer(
        i64::try_from(limit + 1).unwrap_or(i64::MAX),
    ));
    let sql = page_sql(transaction.is_postgres(), invocations.len());
    let (transaction, rows) = query(transaction, &sql, parameters).await?;
    let id = |row: &Row, column: &str| row[column].as_i64().unwrap_or(after);
    let cursor = match rows.get(limit) {
        Some(left_out) => id(left_out, "first_new") - 1,
        None => rows
            .iter()
            .map(|row| id(row, "last_new"))
            .max()
            .unwrap_or(after),
    };
    let page: Vec<String> = rows
        .iter()
        .take(limit)
        .filter_map(|row| row["statement_id"].as_str().map(str::to_owned))
        .collect();
    Ok((transaction, (page, cursor)))
}

/// Each of `statements` summarised from its events in start order: first facts, start, last outcome, kept SQL and resource name.
async fn summaries(
    transaction: ControlTransaction,
    invocations: &[String],
    statements: &[String],
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let mut parameters: Vec<Parameter> = invocations.iter().cloned().map(Parameter::Text).collect();
    parameters.extend(statements.iter().cloned().map(Parameter::Text));
    let sql = summaries_sql(
        transaction.is_postgres(),
        invocations.len(),
        statements.len(),
    );
    query(transaction, &sql, parameters).await
}

/// The summaries over `invocations` names (`$1..`), then `statements` IDs; PostgreSQL looks up each key by index, as `page_sql` does.
pub(crate) fn summaries_sql(postgres: bool, invocations: usize, statements: usize) -> String {
    let within = placeholders(1, invocations);
    let columns = "invocation_id, invocation_sequence, occurred_at, event_id, event_type, statement_id, run_id, resource_id,
        resource_attempt_id, operation_id, intent, statement_kind, purpose, sql_digest, started_at, query_id,
        error_type, error_code, duration_ms, row_count, affected_rows, outcome";
    let facts = if postgres {
        format!(
            "SELECT event.* FROM (VALUES {listed}) AS listed(statement_id)
    CROSS JOIN LATERAL (
        SELECT {columns} FROM recall_events
        WHERE recall_events.statement_id = listed.statement_id AND {events}
        OFFSET 0
    ) AS event",
            listed = rows(invocations + 1, statements),
            events = statement_events(&within),
        )
    } else {
        format!(
            "SELECT {columns}
    FROM recall_events
    WHERE {events} AND statement_id IN ({listed})",
            listed = placeholders(invocations + 1, statements),
            events = statement_events(&within),
        )
    };
    let resources = if postgres {
        "SELECT keyed.invocation_id, keyed.resource_id, named.resource_name, named.resource_kind
    FROM (SELECT DISTINCT invocation_id, resource_id FROM firsts WHERE position = 1) AS keyed
    CROSS JOIN LATERAL (
        SELECT MIN(resource_name) AS resource_name, MIN(resource_kind) AS resource_kind FROM recall_events
        WHERE recall_events.invocation_id = keyed.invocation_id AND recall_events.resource_id = keyed.resource_id
            AND resource_name IS NOT NULL
    ) AS named"
    } else {
        "SELECT invocation_id, resource_id, MIN(resource_name) AS resource_name, MIN(resource_kind) AS resource_kind
    FROM recall_events
    WHERE resource_name IS NOT NULL
        AND (invocation_id, resource_id) IN (SELECT invocation_id, resource_id FROM firsts WHERE position = 1)
    GROUP BY invocation_id, resource_id"
    };
    format!(
        "WITH facts AS (
    {facts}
),
firsts AS (
    SELECT invocation_id, statement_id, run_id, resource_id, resource_attempt_id, operation_id, intent,
        statement_kind, purpose, sql_digest,
        ROW_NUMBER() OVER (PARTITION BY statement_id ORDER BY invocation_sequence, occurred_at, event_id) AS position
    FROM facts
),
started AS (
    SELECT statement_id, MIN(started_at) AS started_at
    FROM (
        SELECT statement_id, occurred_at AS started_at FROM facts WHERE event_type = 'statement_started'
        UNION ALL
        SELECT statement_id, started_at FROM facts WHERE started_at IS NOT NULL
    ) AS starts
    GROUP BY statement_id
),
query_ids AS (
    SELECT statement_id, MAX(query_id) AS query_id FROM facts GROUP BY statement_id
),
terminals AS (
    SELECT statement_id, event_type, occurred_at, query_id, error_type, error_code, duration_ms, row_count,
        affected_rows, outcome,
        ROW_NUMBER() OVER (PARTITION BY statement_id ORDER BY invocation_sequence DESC, occurred_at DESC, event_id DESC) AS position
    FROM facts
    WHERE event_type IN ('statement_completed', 'statement_failed')
),
captures AS (
    SELECT firsts.statement_id, MAX(CASE WHEN artifact.digest IS NOT NULL THEN 1 ELSE 0 END) AS stored
    FROM firsts
    JOIN recall_artifact_refs AS ref
        ON ref.invocation_id = firsts.invocation_id AND ref.digest = 'sha256:' || firsts.sql_digest
    LEFT JOIN recall_artifacts AS artifact ON artifact.digest = ref.digest
    WHERE firsts.position = 1
    GROUP BY firsts.statement_id
),
resources AS (
    {resources}
)
SELECT
    firsts.invocation_id,
    firsts.statement_id,
    firsts.resource_id,
    resources.resource_name,
    resources.resource_kind,
    firsts.intent,
    firsts.statement_kind,
    firsts.purpose,
    COALESCE(terminals.query_id, query_ids.query_id) AS query_id,
    started.started_at,
    terminals.occurred_at AS ended_at,
    CASE terminals.event_type
        WHEN 'statement_completed' THEN 'completed'
        WHEN 'statement_failed' THEN CASE WHEN terminals.outcome = 'handled' THEN 'handled' ELSE 'failed' END
        ELSE 'no_terminal'
    END AS outcome,
    terminals.error_type,
    terminals.error_code,
    terminals.duration_ms,
    terminals.row_count,
    terminals.affected_rows,
    COALESCE(captures.stored, 0) AS sql_available,
    CASE captures.stored WHEN 1 THEN NULL WHEN 0 THEN 'expired_or_not_captured' ELSE 'not_captured' END
        AS sql_unavailable_reason
FROM firsts
LEFT JOIN started ON started.statement_id = firsts.statement_id
LEFT JOIN query_ids ON query_ids.statement_id = firsts.statement_id
LEFT JOIN terminals ON terminals.statement_id = firsts.statement_id AND terminals.position = 1
LEFT JOIN captures ON captures.statement_id = firsts.statement_id
LEFT JOIN resources ON resources.invocation_id = firsts.invocation_id AND resources.resource_id = firsts.resource_id
WHERE firsts.position = 1
ORDER BY started.started_at, firsts.statement_id"
    )
}
