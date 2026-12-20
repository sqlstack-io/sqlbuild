//! Typed HTTP responses shared with the generated OpenAPI contract.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::_helpers::authentication::password_sessions;
use crate::api::_helpers::authentication::{cli_login, oidc};
use crate::api::_helpers::resources::{
    administrators, audit, changed_builds, changes, location_health, location_work,
    person_bootstrap, person_checks, person_cost, person_location_work, person_maintenance,
    person_node_sql, person_operations, person_plans, person_preferences, person_reads,
    person_republish, person_run_follow, person_selection, run_reads, runs, server_health,
    service_accounts, snapshots, trigger_reads, warehouse_metadata,
};
use dagnet_auth::credentials::models::AuthenticatedPerson;

#[derive(Debug, utoipa::OpenApi)]
#[openapi(paths(
    administrators::change,
    administrators::assign,
    administrators::people,
    administrators::holdings,
    administrators::definitions,
    administrators::server,
    crate::api::_helpers::authentication::service_keys::keys_only_mode,
    service_accounts::list,
    service_accounts::create,
    service_accounts::rotate,
    service_accounts::revoke,
    service_accounts::disable,
    service_accounts::role,
    audit::read,
    person_operations::request_job,
    person_operations::request_adhoc,
    person_operations::check_adhoc,
    person_operations::cancel_run,
    person_operations::rerun,
    person_operations::retry_member,
    person_operations::cancel_member,
    person_operations::confirm_stopped,
    person_operations::change_trigger,
    person_operations::change_triggers,
    person_operations::recent_runs,
    person_operations::acknowledge,
    person_operations::acknowledgements,
    person_operations::acknowledge_attention,
    person_operations::dismiss_skipped_event,
    person_operations::attention_acknowledgements,
    person_reads::run_nodes,
    person_reads::run_node_changes,
    person_reads::run_family,
    person_reads::run_root_failures,
    person_reads::run_edges,
    person_reads::nodes,
    person_reads::node_states,
    person_reads::node_runs,
    person_reads::run_events,
    person_reads::lost_run_blocks,
    person_reads::run_statements,
    person_run_follow::follow_run,
    person_reads::run_ignored_audits,
    person_reads::run_warehouses,
    person_reads::run_cost,
    person_reads::cost_summary,
    person_cost::cost_selection,
    person_cost::cost_series,
    person_reads::node_costs,
    person_reads::run_statement_sql,
    person_reads::run_check_evidence,
    person_reads::run_output,
    person_reads::run_output_index,
    person_reads::run_output_lines,
    person_reads::run_output_search,
    person_reads::run_output_matches,
    person_reads::run_output_download,
    person_reads::run_node_error,
    person_reads::run_node_errors,
    person_reads::jobs,
    person_reads::job,
    person_reads::providers,
    person_reads::triggers,
    person_reads::ticks,
    person_reads::target_ticks,
    person_reads::trigger_changes,
    person_reads::sensor_state,
    person_reads::sensor_events,
    person_reads::snapshots,
    person_reads::health,
    person_reads::problems,
    person_reads::platform_events,
    person_operations::catalog,
    person_operations::statistics,
    person_operations::fingerprint,
    person_operations::node_status,
    person_operations::column_lineage,
    person_checks::list,
    person_checks::history,
    person_checks::sql,
    person_checks::evidence,
    person_maintenance::read,
    person_maintenance::lost_run_blocks,
    person_bootstrap::read,
    person_preferences::set,
    person_maintenance::coverage,
    person_location_work::request,
    person_location_work::request_sync,
    person_location_work::result,
    person_location_work::request_model_preview,
    person_location_work::preview_result,
    person_republish::request,
    person_republish::read,
    person_republish::discovered,
    person_plans::request,
    person_plans::leave,
    person_plans::cancel,
    person_plans::read,
    person_plans::summary,
    person_plans::rows,
    person_plans::diff,
    person_selection::evaluate,
    person_selection::vocabulary,
    person_selection::variables,
    person_selection::past_runs,
    person_node_sql::read,
    password_sessions::login,
    password_sessions::current,
    password_sessions::logout,
    password_sessions::change_password,
    password_sessions::create_person,
    cli_login::start,
    cli_login::approve,
    cli_login::claim,
    oidc::login,
    oidc::callback,
    changes::subscribe,
    changes::subscribe_person,
    location_health::report,
    location_health::recent,
    server_health::livez,
    server_health::health,
    server_health::details,
    location_work::poll,
    location_work::complete,
    location_work::result,
    location_work::progress,
    snapshots::publish,
    snapshots::current,
    snapshots::metadata,
    runs::execution,
    runs::report,
    runs::report_batch,
    runs::heartbeat,
    runs::output,
    runs::output_batch,
    runs::recall,
    run_reads::recent,
    run_reads::nodes,
    run_reads::invocations,
    run_reads::recall,
    run_reads::recall_deliveries,
    run_reads::recall_delivery_page,
    trigger_reads::current,
    trigger_reads::events,
    trigger_reads::ticks,
    warehouse_metadata::report,
    warehouse_metadata::preview_copy,
    changed_builds::report,
    warehouse_metadata::statistics_due,
    warehouse_metadata::sync_due,
    warehouse_metadata::watermark,
    warehouse_metadata::record_hashes,
    warehouse_metadata::record_removal,
    warehouse_metadata::scan_tokens,
    warehouse_metadata::scan_token
))]
pub(crate) struct ControlApi;

/// A page of runs, newest first; the `before_*` pair names the last run of the previous page, and `node` keeps the runs that select that node. `queued` lists the queue instead.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunsQuery {
    pub(crate) limit: Option<u32>,
    #[serde(default)]
    pub(crate) queued: bool,
    pub(crate) before_queued_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) before_run_id: Option<uuid::Uuid>,
    pub(crate) node: Option<String>,
}

/// A page of platform events, newest first; `before` is the last storage ID of the previous page.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlatformEventsQuery {
    pub(crate) before: Option<i64>,
    pub(crate) limit: Option<u32>,
}

/// A person asks a location to preview one model's rows.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PersonPreviewRequest {
    pub request_id: Uuid,
    pub model: String,
    /// Rows to read, from 1 to 1,000, placed in the query.
    pub limit: u32,
    /// Read unbuilt upstreams from this target instead of the target's `defer_preview_to`.
    #[serde(default)]
    pub defer_to: Option<String>,
}

/// How long a republish request or read waits for its result, in seconds.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RepublishWaitQuery {
    pub(crate) wait: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadQuery {
    pub(crate) limit: Option<u32>,
}

/// A target's ticks scheduled at or after `since`, at most `limit`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TargetTicksQuery {
    pub(crate) since: chrono::DateTime<chrono::Utc>,
    pub(crate) limit: Option<u32>,
}

/// A cost read's window in days (default 7, at most 90) and, for history, its row limit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CostQuery {
    pub(crate) days: Option<u32>,
    pub(crate) limit: Option<u32>,
}

/// A selection's cost read: its window in days and the selection, as `sqb build` takes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CostSelectionQuery {
    pub(crate) days: Option<u32>,
    #[serde(default)]
    pub(crate) select: String,
    #[serde(default)]
    pub(crate) exclude: String,
}

/// A batch of daily cost series: the selection's read and the groups, as JSON.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CostSeriesQuery {
    pub(crate) days: Option<u32>,
    #[serde(default)]
    pub(crate) select: String,
    #[serde(default)]
    pub(crate) exclude: String,
    pub(crate) groups: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunEventsQuery {
    pub(crate) after: Option<i64>,
    pub(crate) limit: Option<u32>,
    #[serde(default)]
    pub(crate) types: String,
}

/// The version of a run's nodes a page holds, from the last answer it applied.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunNodeChangesQuery {
    /// The `version` of the last answer; without it, every node.
    pub(crate) since: Option<i64>,
}

/// The version of a run's family a page holds, from the last answer it applied.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunFamilyQuery {
    /// The `version` of the last answer; without it, every run.
    pub(crate) since: Option<i64>,
}

/// A page of a run's statements: those with events after the cursor `after`, at most `limit`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunStatementsQuery {
    pub(crate) after: Option<i64>,
    pub(crate) limit: Option<u32>,
}

/// Where a run's page left off following one run: each part is read on from its own cursor.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunFollowQuery {
    /// Events after this storage cursor; defaults to 0, every event.
    pub(crate) events_after: Option<i64>,
    /// Maximum events; defaults to 1000, capped at 5000. A full page reads on from its last `storage_id`.
    pub(crate) events_limit: Option<u32>,
    /// Comma-separated event types to return; every type when empty.
    #[serde(default)]
    pub(crate) event_types: String,
    /// Statements with events stored after this cursor; defaults to 0, every statement.
    pub(crate) statements_after: Option<i64>,
    /// Maximum statements; defaults to 1000, capped at 5000. A full page reads on from its `cursor`.
    pub(crate) statements_limit: Option<u32>,
    /// Read the run's output too: its index, and its lines from `output_from` or the last of them.
    #[serde(default)]
    pub(crate) output: bool,
    /// The first output line to read, from 1; the last lines when absent.
    pub(crate) output_from: Option<i64>,
    /// Maximum output rows, at most 2,000.
    pub(crate) output_limit: Option<u32>,
}

/// What a run's page follows of one run, in one read: its events and statements since the cursors given, and its output when asked.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub(crate) struct RunFollowRecord {
    /// Event metadata oldest first, without payloads.
    pub(crate) events: Vec<crate::runs::models::RunEventRecord>,
    /// Statement metadata in start order, each with the cursor to read on from.
    pub(crate) statements: Vec<crate::warehouse_history::models::RunStatementRecord>,
    pub(crate) output: FollowedOutput,
}

/// The run's output as the follow read found it.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum FollowedOutput {
    /// Output was not asked for.
    NotAsked,
    /// The server keeps no run output, so the run's Recall output stands in.
    NotKept,
    /// The person may not view the evidence of every node the run selected.
    Refused,
    /// The run's output index and the page of lines asked for.
    Read {
        index: crate::run_output::models::RunOutputIndex,
        page: crate::run_output::models::OutputPage,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StatementSqlQuery {
    pub(crate) statement_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadAuditQuery {
    pub(crate) after: Option<i64>,
    pub(crate) before: Option<i64>,
    pub(crate) limit: Option<u32>,
}

/// Finished runs' worker invocations of a location target that ended at or after `since`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecallDeliveriesQuery {
    pub(crate) since: chrono::DateTime<chrono::Utc>,
}

/// One page of an invocation's rows, from `table` and `offset` when continuing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecallDeliveryPageQuery {
    pub(crate) invocation: String,
    pub(crate) table: Option<sqlbuild_recall::schema::models::Table>,
    pub(crate) offset: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunRecallQuery {
    pub(crate) invocation: String,
    pub(crate) limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CheckResultPath {
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) binding_key: String,
    pub(crate) event_id: uuid::Uuid,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RunNodePath {
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) run_id: uuid::Uuid,
    pub(crate) node_key: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RunCheckResultPath {
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) run_id: uuid::Uuid,
    pub(crate) result_id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RunRecallPath {
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) run_id: uuid::Uuid,
    pub(crate) view: String,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ReadResource {
    Run,
    Trigger,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MutationResponse {
    pub applied: bool,
}

/// Each change of a trigger batch, in order: applied, or already made by an earlier request with the same event ID.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TriggerBatchResponse {
    pub applied: Vec<bool>,
}

/// A trigger batch that changed nothing, because these sensors would turn on with missed events and neither a `resume` nor an `on_resume`.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TriggerChoiceNeededBody {
    pub error: String,
    pub sensors: Vec<crate::sensors::models::SensorChoiceNeeded>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ApiErrorBody {
    pub error: String,
    /// Why a 4xx other than 401, 403 or 404 refused the request, from a closed set; absent on other errors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ApiErrorCode>,
    /// The request body field the refusal names, as a dotted path such as `change.reason_code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// The run the refused request addressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<uuid::Uuid>,
    /// Existing durable denial audit ID; absent when no decision was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<uuid::Uuid>,
    /// This request's ID, as the server log and the `x-request-id` header name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<uuid::Uuid>,
    /// The control database failure behind the error, when one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<ErrorCause>,
}

/// Why the server refused a request with a 4xx status other than 401, 403 or 404, whose status already says why and whose body stays minimal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApiErrorCode {
    /// The request breaks one of the server's rules; the message says which.
    InvalidRequest,
    /// The body isn't JSON the server can parse.
    MalformedBody,
    /// The body is JSON, but `field` is missing, unknown or of the wrong type.
    WrongShape,
    BodyTooLarge,
    UnsupportedMediaType,
    Conflict,
    /// The location the request needs hasn't checked in.
    NotCheckingIn,
    /// The location process hasn't checked in for this target yet; it may retry after its next check-in.
    UnregisteredInstance,
    /// A pinned snapshot the request reads no longer decodes.
    UnreadableSnapshot,
    RateLimited,
    /// The location or worker runs a different SQLBuild release than the server.
    ReleaseMismatch,
    /// A code from a newer server than this client.
    #[serde(other)]
    Other,
}

impl ApiErrorCode {
    /// The code a refusal with `status` has when nothing more specific set one; `None` outside 4xx and for 401, 403 and 404.
    pub(crate) const fn for_status(status: axum::http::StatusCode) -> Option<Self> {
        Some(match status {
            axum::http::StatusCode::BAD_REQUEST => Self::InvalidRequest,
            axum::http::StatusCode::CONFLICT => Self::Conflict,
            axum::http::StatusCode::PAYLOAD_TOO_LARGE => Self::BodyTooLarge,
            axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE => Self::UnsupportedMediaType,
            axum::http::StatusCode::UNPROCESSABLE_ENTITY => Self::WrongShape,
            axum::http::StatusCode::TOO_MANY_REQUESTS => Self::RateLimited,
            _ => return None,
        })
    }

    /// The code as the response body spells it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::MalformedBody => "malformed_body",
            Self::WrongShape => "wrong_shape",
            Self::BodyTooLarge => "body_too_large",
            Self::UnsupportedMediaType => "unsupported_media_type",
            Self::Conflict => "conflict",
            Self::NotCheckingIn => "not_checking_in",
            Self::UnregisteredInstance => "unregistered_instance",
            Self::UnreadableSnapshot => "unreadable_snapshot",
            Self::RateLimited => "rate_limited",
            Self::ReleaseMismatch => "release_mismatch",
            Self::Other => "other",
        }
    }
}

/// A control database failure as an error response names it: its case and since when it has been failing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ErrorCause {
    pub case: crate::health::models::ControlCauseCase,
    pub since: chrono::DateTime<chrono::Utc>,
}

/// The ID the request middleware gives each request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RequestId(pub(crate) uuid::Uuid);

/// A JSON request body whose refusal is an API error naming its code and the field it failed at, unlike axum's plain-text `Json` rejection.
#[derive(Debug)]
pub(crate) struct JsonBody<T>(pub(crate) T);

/// An error response's body and cause, which the request middleware completes with the request's ID and the cause's place.
#[derive(Clone, Debug)]
pub(crate) struct ErrorReply {
    pub(crate) body: ApiErrorBody,
    pub(crate) cause: Option<crate::health::models::ControlCause>,
}

/// How people sign in to this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoginMode {
    Password,
    TrustedProxy,
    Oidc,
    /// `sqb dev` on loopback: no sign-in, every request acts as the local development person.
    Disabled,
    /// No sign-in for people: only service account keys call the server.
    Keys,
}

/// How a server without a session is signed in to, answered before sign-in only where people can't.
#[derive(Clone, Copy, Debug, Serialize, utoipa::ToSchema)]
pub struct LoginModeAnswer {
    pub login_mode: LoginMode,
}

/// What the UI needs first: how people sign in, and what this person may see and do.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ControlBootstrap {
    /// The running SQLBuild version, the same on a server and on `sqb dev`.
    pub version: String,
    pub login_mode: LoginMode,
    pub access: crate::authorization::models::PersonAccess,
    /// The display name a trusted proxy reported for this request, if it reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The email address a trusted proxy reported for this request, if it reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Where signing out goes when a trusted proxy owns the sign-in; absent means no sign-out link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logout_url: Option<String>,
    /// The signed-in person's own UI preferences.
    pub preferences: crate::preferences::models::PersonPreferences,
}

/// SSE invalidation topics; `all` means refetch the authorized REST resources.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChangeNotice {
    pub topic: String,
    /// `node_status` only: the state version after this change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    /// `node_status` only: the version this change applies to; refetch node states when it is not yours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_version: Option<u64>,
    /// `node_status` only: the nodes whose state changed, absent when `full` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<std::collections::BTreeMap<String, crate::node_states::models::NodeState>>,
    /// `node_status` only: too many nodes changed, or the snapshot or changed build is new; refetch node states.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full: Option<bool>,
}

/// Explicit local development scope; never enabled by ordinary server startup.
#[derive(Clone, Debug)]
pub struct DevelopmentScope {
    pub location_id: uuid::Uuid,
    pub target: String,
    pub triggers: bool,
    /// The local person every accepted request acts as.
    pub principal_id: uuid::Uuid,
    /// Names taken in `Host` and `Origin` besides the local ones, each `name` or `name:port`.
    pub allowed_hosts: Vec<String>,
    /// An explicit opt-in to serve without sign-in beyond loopback.
    pub listens_beyond_loopback: bool,
}

/// What a development request's `Host` and `Origin` may say, in lower case.
#[derive(Clone, Debug)]
pub(crate) struct DevelopmentAuthorities {
    pub(crate) hosts: Vec<String>,
    pub(crate) origins: Vec<String>,
}

/// The one way people sign in to this server, if any.
#[derive(Debug, Default)]
pub enum HumanLogin {
    #[default]
    None,
    Development(DevelopmentScope),
    Password(String),
    TrustedProxy(TrustedProxyAuthentication),
    Oidc(OidcAuthentication),
}

impl HumanLogin {
    /// The address people reach the server at, when a sign-in method names it.
    #[must_use]
    pub fn origin(&self) -> Option<&str> {
        match self {
            Self::Password(origin) => Some(origin),
            Self::TrustedProxy(proxy) => Some(&proxy.origin),
            Self::Oidc(oidc) => Some(&oidc.origin),
            Self::None | Self::Development(_) => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct ApiAuthentication {
    pub login: HumanLogin,
    pub default_role: crate::authorization::models::DefaultRole,
}

/// Only the server's installation configuration selects the daemon and container to inspect.
#[derive(Clone, Debug)]
pub struct DockerImageSource {
    pub location_id: uuid::Uuid,
    pub target: String,
    pub socket: std::path::PathBuf,
    pub container: String,
}

#[derive(Clone, Debug)]
pub(crate) struct BrowserOrigin(pub(crate) String);

/// A proxy names each signed-in person in a header that only `trusted_peers` may supply.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedProxyAuthentication {
    pub origin: String,
    /// The proxy's addresses; both loopback addresses when unset, for a proxy on the same host.
    #[serde(
        default = "crate::api::_helpers::authentication::proxy_settings::default_trusted_peers"
    )]
    pub trusted_peers: std::collections::BTreeSet<std::net::IpAddr>,
    /// Host names a Host-preserving proxy sends, beyond loopback names and the origin's host.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    /// Usernames pre-bound to existing principals; a binding wins over provisioning.
    #[serde(default)]
    pub identities: std::collections::BTreeMap<String, uuid::Uuid>,
    /// The header naming the signed-in person.
    #[serde(
        default = "crate::api::_helpers::authentication::proxy_settings::default_username_header"
    )]
    pub username_header: String,
    /// A header carrying the person's display name, shown in the UI and never stored.
    #[serde(default)]
    pub display_name_header: Option<String>,
    /// A header carrying the person's email address, shown in the UI and never stored.
    #[serde(default)]
    pub email_header: Option<String>,
    #[serde(default)]
    pub unknown_users: UnknownProxyUsers,
    /// Where the UI's sign-out link goes, since only the proxy can end its own sign-in.
    #[serde(default)]
    pub proxy_logout_url: Option<String>,
}

/// What happens to a proxy username that is neither bound nor provisioned yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownProxyUsers {
    /// Create the person with the installation-wide viewer role; admins grant more in the UI.
    #[default]
    ProvisionViewer,
    /// Refuse the request.
    Reject,
}

/// Who the proxy says this request's person is, beyond the username; read per request, never stored.
#[derive(Clone, Debug, Default)]
pub(crate) struct ProxyProfile {
    pub(crate) display_name: Option<String>,
    pub(crate) email: Option<String>,
}

/// The proxy's sign-out URL, shown to people signed in through it.
#[derive(Clone, Debug)]
pub(crate) struct ProxyLogoutUrl(pub(crate) String);

/// Exact issuer/subject bindings authenticate existing people; beta group mappings grant roles.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OidcAuthentication {
    pub origin: String,
    pub issuer: String,
    pub client_id: String,
    pub client_secret_env: Option<String>,
    pub certificate_authority: Option<std::path::PathBuf>,
    pub identities: std::collections::BTreeMap<String, uuid::Uuid>,
    /// The ID-token claim that lists the person's groups; no claim means no groups.
    #[serde(default)]
    pub groups_claim: Option<String>,
    #[serde(default)]
    pub group_roles: Vec<GroupRole>,
}

/// The verified ID token's claims beyond the standard ones, read only for the groups claim.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct OidcExtraClaims(pub(crate) serde_json::Map<String, serde_json::Value>);

impl openidconnect::AdditionalClaims for OidcExtraClaims {}

/// Members of an identity-provider group get a role, optionally in one location and target.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupRole {
    pub group: String,
    pub role: crate::authorization::models::RoleKey,
    pub location_id: Option<uuid::Uuid>,
    pub target: Option<String>,
}

#[derive(Debug)]
pub(crate) struct OidcRuntime {
    pub(crate) settings: OidcAuthentication,
    pub(crate) client_secret: Option<openidconnect::ClientSecret>,
    pub(crate) http: reqwest::Client,
    pub(crate) configuration_id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct OidcCallback {
    pub(crate) state: Option<openidconnect::CsrfToken>,
    pub(crate) code: Option<openidconnect::AuthorizationCode>,
}

#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ExternalIdentityResponse {
    pub principal_id: uuid::Uuid,
    pub session_id: uuid::Uuid,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub csrf_token: String,
}

impl std::fmt::Debug for ExternalIdentityResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExternalIdentityResponse")
            .field("principal_id", &self.principal_id)
            .field("session_id", &self.session_id)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordLoginRequest {
    pub(crate) username: String,
    pub(crate) password: String,
}

impl std::fmt::Debug for PasswordLoginRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordLoginRequest")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordChangeRequest {
    pub(crate) current_password: String,
    pub(crate) new_password: String,
}

impl std::fmt::Debug for PasswordChangeRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordChangeRequest")
            .finish_non_exhaustive()
    }
}

/// A person to add who signs in with a password: their sign-in name, first password and built-in role everywhere, if any.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordPersonRequest {
    pub(crate) name: String,
    pub(crate) password: String,
    #[serde(default)]
    pub(crate) role: Option<crate::authorization::models::BuiltinRole>,
}

impl std::fmt::Debug for PasswordPersonRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordPersonRequest")
            .field("name", &self.name)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// The person just added.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonCreated {
    pub principal_id: uuid::Uuid,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct PasswordSessionResponse {
    pub identity: dagnet_auth::credentials::models::SessionIdentity,
    pub csrf_token: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CliLoginStartRequest {
    pub(crate) client_hash: String,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum BrowserLoginMethod {
    Password,
    Oidc,
    Proxy,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CliLoginApprovalRequest {
    pub(crate) browser_code: String,
    pub(crate) approve: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CliLoginClaimRequest {
    pub(crate) flow_id: uuid::Uuid,
    pub(crate) client_secret: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct CliLoginSessionResponse {
    pub(crate) identity: dagnet_auth::credentials::models::SessionIdentity,
    pub(crate) bearer: String,
}

impl std::fmt::Debug for CliLoginApprovalRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CliLoginApprovalRequest")
            .field("approve", &self.approve)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CliLoginClaimRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CliLoginClaimRequest")
            .field("flow_id", &self.flow_id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CliLoginSessionResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CliLoginSessionResponse")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PasswordSessionResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasswordSessionResponse")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AuthenticationDenial {
    pub error: String,
    pub request_id: uuid::Uuid,
}

#[derive(Clone, Debug)]
pub(crate) struct ChangeFeed {
    pub(crate) sender: tokio::sync::broadcast::Sender<crate::changes::models::ChangeMessage>,
    pub(crate) stopped: tokio::sync::watch::Receiver<bool>,
}

/// Who reads a change stream, rechecked before every event; credentials are sensitive header values.
#[derive(Debug)]
pub(crate) enum ChangeSubscriber {
    /// The loopback development scope, which has no credential to recheck.
    Development,
    /// A location token.
    Location(axum::http::HeaderValue),
    /// A person, by browser or CLI session or by trusted proxy; sees no run IDs.
    Person {
        principal_id: uuid::Uuid,
        session: Option<axum::http::HeaderValue>,
        default_role: crate::authorization::models::DefaultRole,
    },
}

/// Sensitive headers redact the bearer from Debug output and all wire notifications.
#[derive(Debug)]
pub(crate) struct ChangeStream {
    pub(crate) store: dagnet_store::store::models::ControlStore,
    pub(crate) subscriber: ChangeSubscriber,
    pub(crate) location_id: uuid::Uuid,
    pub(crate) target: String,
    pub(crate) target_hash: String,
    pub(crate) receiver: tokio::sync::broadcast::Receiver<crate::changes::models::ChangeMessage>,
    pub(crate) updates:
        tokio::sync::broadcast::Receiver<crate::node_states::models::NodeStatusUpdate>,
    /// Keeps the target's node states refreshed while the stream is open.
    pub(crate) _watch: crate::node_states::models::NodeStatesWatch,
    pub(crate) stopped: tokio::sync::watch::Receiver<bool>,
    pub(crate) keepalive: tokio::time::Interval,
    pub(crate) initial: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ControlClient {
    pub(crate) client: reqwest::Client,
    pub(crate) authorization: reqwest::header::HeaderValue,
    pub(crate) base_url: reqwest::Url,
}

/// One file of the built web UI, embedded at compile time and served at `path`.
#[derive(Debug)]
pub(crate) struct UiAsset {
    pub(crate) path: &'static str,
    pub(crate) body: &'static [u8],
}

/// A decompressing reader that fails once it would yield more than `remaining` bytes.
#[derive(Debug)]
pub(crate) struct BoundedReader<R> {
    pub(crate) inner: R,
    pub(crate) remaining: usize,
    pub(crate) exceeded: bool,
}

/// What the server was started with, reported by the settings read.
#[derive(Clone, Debug, Default)]
pub struct ServerFacts {
    pub version: String,
    /// How long an API request takes before the server logs where its time went.
    pub slow_request: crate::health::models::SlowRequestLimit,
    /// How long an API request takes before the server records it in Recall's `server_requests`.
    pub server_request_threshold: crate::health::models::ServerRequestThreshold,
    /// How long the control database keeps recorded requests.
    pub server_requests: crate::health::models::ServerRequestRetention,
    /// Estimated decoded bytes of snapshots kept for every reader to share.
    pub snapshot_cache: crate::snapshots::models::SnapshotCacheLimit,
    /// Whether this process runs the scheduler loop.
    pub scheduler: bool,
    /// Which locations republish without credentials.
    pub anonymous_republish: crate::api::models::AnonymousRepublish,
    /// Whether run lists, details and logs take requests without credentials, and with their output and error text.
    pub anonymous_run_reads: crate::api::models::AnonymousRunReads,
    pub audit: dagnet_auth::credentials::models::AuditRetention,
    pub statistics: crate::warehouse_metadata::models::StatisticsRetention,
    pub snapshots: crate::snapshots::models::SnapshotRetention,
    pub run_logs: crate::runs::models::RunLogRetention,
    pub state_history: crate::warehouse_metadata::models::StateHistoryRetention,
    /// Each launcher's `pool_caps`; empty where this server runs no launcher.
    pub pool_caps: crate::declarations::models::ServerPoolCaps,
    /// How long an acknowledged attention condition stays hidden while unchanged.
    pub attention_snooze: crate::acknowledgements::models::AttentionSnooze,
    /// How long a lost run blocks the nodes it may still write when its statements can't be confirmed stopped.
    pub stale_claim_timeout: crate::lost_runs::models::StaleClaimTimeout,
    /// The address people reach the server at, which sensor events link runs under; `None` without a sign-in origin.
    pub origin: Option<String>,
    /// Where run output is kept; `None` on a server that keeps none, which refuses output reads and batches.
    pub output: Option<crate::run_output::models::OutputStore>,
    /// The server's health, kept in memory and shared with its scheduler.
    pub health: crate::health::models::ServerHealth,
}

/// The server's version, storage, sign-in and retention, for administrators.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ServerSettings {
    pub version: String,
    pub login_mode: LoginMode,
    /// Whether this server runs the scheduler; another server may hold the lease.
    pub scheduler: bool,
    pub installation: crate::platform::models::InstallationRecord,
    pub retention: ServerRetention,
}

/// How long the server keeps each kind of record.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ServerRetention {
    pub audit_days: i64,
    pub statistics_days: i64,
    /// Publications kept per location target.
    pub snapshots_kept: i64,
    /// Days a finished run keeps its log of events, statements and output.
    pub run_log_days: i64,
    /// Finished runs per location target that keep their logs.
    pub run_logs_kept: i64,
    /// Builds of each node, and results of each check, the store mirrors from the warehouse.
    pub state_history_versions: i64,
    pub platform_alert_days: i64,
    pub heartbeat_days: i64,
    pub location_health_days: i64,
    pub sensor_evaluation_days: i64,
}

/// When each service key's refusal was last audited, kept per router so the throttle stays local.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyRefusals(pub(crate) Arc<Mutex<HashMap<uuid::Uuid, Instant>>>);

/// A request without credentials that the server's anonymous republish setting let through to a republish route.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnonymousRepublisher;

/// Who asks for or reads a republish: the signed-in person, or no one on a request `AnonymousRepublisher` marks; any other request is refused before the handler runs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Republisher(pub(crate) Option<Uuid>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Republisher {
    type Rejection = axum::http::StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        match (
            parts.extensions.get::<AuthenticatedPerson>(),
            parts.extensions.get::<AnonymousRepublisher>(),
        ) {
            (Some(AuthenticatedPerson(principal, _)), _) => Ok(Self(Some(*principal))),
            (None, Some(AnonymousRepublisher)) => Ok(Self(None)),
            (None, None) => Err(axum::http::StatusCode::UNAUTHORIZED),
        }
    }
}

/// Which locations republish without credentials: `[server] allow_anonymous_republish`, unless the location's own entry in `[server.anonymous_republish_locations]` says otherwise. Only the server's configuration sets either.
#[derive(Clone, Debug, Default)]
pub struct AnonymousRepublish {
    pub allowed: bool,
    pub locations: std::collections::BTreeMap<Uuid, bool>,
}

impl AnonymousRepublish {
    /// Whether `location_id` takes republish requests, and their status and discovered-set reads, without credentials.
    #[must_use]
    pub fn allows(&self, location_id: Uuid) -> bool {
        self.locations
            .get(&location_id)
            .copied()
            .unwrap_or(self.allowed)
    }
}

/// Whether run lists, a run's details and its logs take requests without credentials, and whether those reads include output and error text: `[server.anonymous_run_reads]`, off unless the server's configuration turns it on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnonymousRunReads {
    pub enabled: bool,
    pub evidence: bool,
}
