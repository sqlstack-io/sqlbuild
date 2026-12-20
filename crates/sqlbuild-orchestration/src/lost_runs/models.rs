//! A lost run's block on the nodes its warehouse statements may still write: how long it lasts, what a page offers to clear, and a person's confirmation that clears it.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A person's confirmation that a lost run's warehouse statements stopped, which clears every node it still blocks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmStoppedRequest {
    pub reason: String,
    /// Where the person confirmed it, recorded with the confirmation; `api` when not given.
    #[serde(default = "ConfirmedFrom::api")]
    pub from: ConfirmedFrom,
}

/// Where a person confirmed a lost run's statements stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmedFrom {
    Ui,
    Cli,
    Api,
}

impl ConfirmedFrom {
    const fn api() -> Self {
        Self::Api
    }
}

/// Nodes a lost run blocks while its warehouse statements may still write them, until they clear by themselves or a person confirms its statements stopped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LostRunBlock {
    /// The lost run.
    pub run_id: Uuid,
    pub node_keys: BTreeSet<String>,
    /// When the scheduler ended the run because its worker was lost.
    pub lost_at: DateTime<Utc>,
    /// When the nodes clear by themselves.
    pub clears_at: DateTime<Utc>,
    /// The warehouse user its worker connected as, whose query history shows whether its statements stopped, when it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warehouse_user: Option<String>,
}

/// What a run's page offers to confirm stopped: the lost runs still blocking the nodes this run failed for them, and the nodes this run, if lost, still blocks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LostRunBlocks {
    /// Each lost run still blocking nodes this run failed with `R015`.
    pub blocked_by: Vec<LostRunBlock>,
    /// The nodes this lost run still blocks; null when it blocks none.
    pub blocking: Option<LostRunBlock>,
}

/// The nodes a confirmation cleared, and whether it was new; a replay clears nothing more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ConfirmedStopped {
    pub applied: bool,
    pub node_keys: BTreeSet<String>,
}

/// How long after the scheduler ends a lost run the nodes it may still write stay blocked when its statements can't be confirmed stopped: `[server] stale_claim_timeout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaleClaimTimeout(chrono::Duration);

impl StaleClaimTimeout {
    /// A duration in the project's format, such as `30m` or `1h`, of at least 15 minutes.
    pub fn parse(text: &str) -> Result<Self, dagnet_store::store::errors::ControlError> {
        use crate::runs::constants::MIN_STALE_CLAIM_TIMEOUT_SECONDS;
        use dagnet_store::store::errors::ControlError;
        let invalid = || {
            ControlError::Invalid(format!(
                "stale_claim_timeout must be a duration of at least 15m, such as \"30m\" or \"2h\", not {text:?}"
            ))
        };
        let digits = dagnet_cursor::algebra::main::parse_duration::parse_duration(text)
            .ok_or_else(invalid)?;
        if digits.years.parse::<i64>().map_err(|_| invalid())? != 0
            || digits.months.parse::<i64>().map_err(|_| invalid())? != 0
        {
            return Err(invalid());
        }
        let seconds = digits.fixed_seconds().ok_or_else(invalid)?;
        if seconds < MIN_STALE_CLAIM_TIMEOUT_SECONDS {
            return Err(invalid());
        }
        chrono::Duration::try_seconds(seconds)
            .map(Self)
            .ok_or_else(invalid)
    }

    /// When a block that started `at` clears; the latest representable time when that is past it.
    pub(crate) fn after(self, at: DateTime<Utc>) -> DateTime<Utc> {
        at.checked_add_signed(self.0)
            .unwrap_or(DateTime::<Utc>::MAX_UTC)
    }
}

impl Default for StaleClaimTimeout {
    fn default() -> Self {
        Self(chrono::Duration::seconds(
            crate::runs::constants::DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS,
        ))
    }
}

/// A run the scheduler ended because its worker stopped or was stopped without reporting, so its warehouse statements may still be writing `node_keys`, the latest run to start each of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Takeover {
    pub run_id: Uuid,
    pub node_keys: BTreeSet<String>,
    /// The warehouse user its worker connected as, when it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warehouse_user: Option<String>,
    /// How many statements it sent without its run tag, which no warehouse search can find.
    #[serde(default)]
    pub untagged_statements: u32,
    /// When the nodes stop being blocked if its statements can't be confirmed stopped: its warehouse deadline plus a margin where the warehouse enforced one, else `stale_claim_timeout` after the scheduler ended it.
    pub clears_at: DateTime<Utc>,
}
