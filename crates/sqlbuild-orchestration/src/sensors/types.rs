//! Compound sensor return values.

use dagnet_store::store::models::ControlTransaction;

/// Selected source definitions by node key, and the key the next page starts after.
pub(crate) type SourcePage = (
    ControlTransaction,
    (Vec<(String, serde_json::Value)>, Option<String>),
);

use crate::sensors::models::{SensorDefinition, SensorEvent};
pub type SensorEvaluationRequest =
    dagnet_server::sensors::models::SensorEvaluationRequest<SensorDefinition, SensorEvent>;
pub(crate) type SensorEvaluationFact =
    dagnet_server::sensors::models::SensorEvaluationFact<SensorDefinition, SensorEvent>;
pub(crate) type NextEvent = dagnet_server::sensors::models::NextEvent<SensorEvent>;
/// An end of a failing streak: when its tick started, then why it failed, its event and that event's summary.
pub(crate) type StreakEnd = (
    chrono::DateTime<chrono::Utc>,
    (Option<String>, Option<String>, Option<String>),
);
pub(crate) type Scanned = dagnet_server::sensors::models::Scanned<SensorEvent>;
