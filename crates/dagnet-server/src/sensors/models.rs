use crate::scheduler::models::TriggerStatus;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
/// The events a paused sensor hasn't handled: what it catches up on, or skips, when it's turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PausedBacklog {
    /// Counted up to 1,000.
    pub events: usize,
    /// Whether counting stopped before the newest event, at 1,000 events or a bounded scan, so there may be more; `events` can then be 0.
    pub more: bool,
}

/// A run a sensor's function asked for; the key defaults to the event ID and the job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestedRun {
    pub job: String,
    pub run_key: String,
}

/// Storage order is authoritative even when a fact's occurrence time predates earlier pages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorCursor {
    pub event_storage_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
}

/// What one call of a sensor's function returned; only the fenced scheduler applies it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorFunctionOutcome {
    /// The function returned `None`.
    Handled {
        cursor: Option<String>,
    },
    Skipped {
        cursor: Option<String>,
        reason: String,
    },
    Requested {
        cursor: Option<String>,
        runs: Vec<RequestedRun>,
    },
    /// The function raised: its traceback.
    Failed {
        error: String,
    },
    TimedOut,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "D: Deserialize<'de>, E: Deserialize<'de>"))]
pub struct SensorEvaluationRequest<D, E> {
    pub evaluation_id: Uuid,
    pub trigger_id: Uuid,
    /// The sensor's name, which the location finds its declaration by.
    pub sensor: String,
    pub location_id: Uuid,
    pub target: String,
    pub snapshot_id: Uuid,
    pub definition: D,
    pub definition_fingerprint: String,
    pub cursor: SensorCursor,
    /// The event the function is called with; `None` for a polling sensor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<E>,
    /// The cursor once the event is handled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_after: Option<SensorCursor>,
    pub epoch: i64,
    pub requested_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensorEvaluationOutcome {
    Requested,
    /// The function returned: runs it started, requests the job's `skip` overlap dropped, or why it skipped.
    Completed {
        cursor: SensorCursor,
        run_ids: Vec<Uuid>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        skipped: Vec<SkippedRequest>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skip_reason: Option<String>,
        /// The operator who skipped the event instead of the function handling it; `skip_reason` is theirs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skipped_by: Option<String>,
    },
    /// The function raised, or asked for something the server refused; `error` explains it.
    Failed {
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    TimedOut,
    /// The tick ended unfinished; only `Unanswered` counts toward a failing sensor.
    Abandoned {
        reason: AbandonReason,
    },
}

/// Why a tick ended before its function's answer was committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AbandonReason {
    /// The location didn't answer before the tick's work expired.
    Unanswered,
    /// The location replaced the work, as when it restarted.
    Superseded,
    /// The location published again while the tick ran.
    Republished,
    /// The sensor was paused while the tick ran.
    Paused,
    /// The sensor's cursor was reset or moved while the tick ran.
    CursorReset,
    /// Another scheduler took over while the tick ran.
    LeaderChanged,
    /// An operator skipped the tick's event while the tick was still out.
    Skipped,
}

/// A run key the sensor matched but did not queue: the job's overlap is `skip` and `active_run_id` was active.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkippedRequest {
    pub run_key: String,
    pub active_run_id: Uuid,
}

/// The runs one evaluation queued and the requests it skipped, in request order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SensorRequests {
    pub run_ids: Vec<Uuid>,
    pub skipped: Vec<SkippedRequest>,
}

impl<D, E> SensorEvaluationRequest<D, E> {
    /// The value the function sees as `ctx.cursor`: a polling sensor's own value; an event sensor's position belongs to the server.
    pub fn function_cursor(&self) -> Option<&str> {
        self.cursor
            .custom
            .as_deref()
            .filter(|_| self.event.is_none())
    }
}

impl SensorEvaluationOutcome {
    pub const COMPLETED: &'static str = "completed";
    pub const ABANDONED: &'static str = "abandoned";

    #[must_use]
    pub const fn phase(&self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Completed { .. } => "completed",
            Self::Failed { .. } => "failed",
            Self::TimedOut => "timed_out",
            Self::Abandoned { .. } => "abandoned",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensorEvaluationFact<D, E> {
    pub request: SensorEvaluationRequest<D, E>,
    pub outcome: SensorEvaluationOutcome,
}

/// What the newest tick leaves for the next: resume it, wait until a time, or go ahead; `Recheck` goes ahead because the newest tick no longer decodes.
#[derive(Debug)]
pub enum PreviousTick<D, E> {
    Resume(Box<SensorEvaluationRequest<D, E>>),
    Wait(DateTime<Utc>),
    Proceed,
    Recheck,
}

#[derive(Debug, Deserialize)]
pub struct DueSensor<D> {
    pub trigger_id: Uuid,
    pub name: String,
    pub location_id: Uuid,
    pub target: String,
    pub snapshot_id: Uuid,
    pub definition_json: D,
    pub status: TriggerStatus,
}

/// Where a sensor reads events: its trigger, location, target and snapshot, and the UI origin run links start with.
#[derive(Clone, Copy, Debug)]
pub struct EventScope<'a> {
    pub trigger_id: Uuid,
    pub location_id: Uuid,
    pub target: &'a str,
    pub snapshot_id: Uuid,
    pub origin: Option<&'a str>,
}

/// The oldest event a sensor has not handled, or how far its cursor may move without one.
#[derive(Debug)]
pub enum NextEvent<E> {
    Found {
        event: Box<E>,
        cursor_after: SensorCursor,
    },
    /// No matching event: the cursor past what was read, and whether more remains to read now.
    Nothing { cursor: SensorCursor, more: bool },
}
/// Which way a condition reads its events: forward after a cursor position, or back from before one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    After(i64),
    Before(i64),
}

/// The matching events one page held, at most the limit asked for, in reading order.
#[derive(Debug)]
pub struct Scanned<E> {
    pub events: Vec<E>,
    /// The position of the last row read: the last match when the limit stopped the read.
    pub last: Option<i64>,
    /// Whether the page was full, so more may follow.
    pub full: bool,
    /// Rows of a kind the sensor watches that can't be read, passed over in reading order.
    pub unreadable: Vec<crate::events::models::UnreadableRow>,
}
impl<E> Default for Scanned<E> {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            last: None,
            full: false,
            unreadable: Vec::new(),
        }
    }
}
impl<E> Scanned<E> {
    pub fn next_event(mut self, cursor: &SensorCursor) -> NextEvent<E> {
        let after = SensorCursor {
            event_storage_id: self.last.unwrap_or(cursor.event_storage_id),
            ..cursor.clone()
        };
        match self.events.pop() {
            Some(event) => NextEvent::Found {
                event: Box::new(event),
                cursor_after: after,
            },
            None => NextEvent::Nothing {
                cursor: after,
                more: self.full,
            },
        }
    }
}
impl Direction {
    /// The predicate and order a page reads `column` in, with the position as parameter `$index`.
    pub fn page_clause(
        self,
        column: &str,
        index: usize,
    ) -> (String, dagnet_store::store::models::Parameter) {
        match self {
            Direction::After(position) => (
                format!("{column}>${index} ORDER BY {column}"),
                dagnet_store::store::models::Parameter::Integer(position),
            ),
            Direction::Before(position) => (
                format!("{column}<${index} ORDER BY {column} DESC"),
                dagnet_store::store::models::Parameter::Integer(position),
            ),
        }
    }
}
