use chrono::{DateTime, Utc};
use dagnet_server::health::models::TimedRequest;
use std::sync::Arc;
use uuid::Uuid;
/// How long an API request takes before the server logs where its time went; one second unless the server config sets `slow_request_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlowRequestLimit(pub std::time::Duration);

impl Default for SlowRequestLimit {
    fn default() -> Self {
        Self(crate::health::constants::DEFAULT_SLOW_REQUEST)
    }
}

/// How long an API request takes before the server records it in Recall's `server_requests`; one second unless the server config sets `server_request_threshold_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerRequestThreshold(pub std::time::Duration);

impl Default for ServerRequestThreshold {
    fn default() -> Self {
        Self(crate::health::constants::DEFAULT_SERVER_REQUEST_THRESHOLD)
    }
}

/// Installation configuration: how many days the control database keeps recorded requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerRequestRetention {
    days: u16,
}

impl ServerRequestRetention {
    pub fn days(days: u16) -> Result<Self, dagnet_store::store::errors::ControlError> {
        if days == 0 {
            return Err(dagnet_store::store::errors::ControlError::Invalid(
                "[retention] server_request_days must be between 1 and 65535".into(),
            ));
        }
        Ok(Self { days })
    }

    pub(crate) fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - chrono::Duration::days(i64::from(self.days))
    }
}

impl Default for ServerRequestRetention {
    fn default() -> Self {
        Self {
            days: crate::health::constants::DEFAULT_SERVER_REQUEST_DAYS,
        }
    }
}

/// Where a timed request goes once it reaches a limit: the server log at `slow`, and Recall at `recall`, through a queue the server's Recall writer drains; a request the full queue refuses is counted in `dropped`.
#[derive(Clone, Debug)]
pub(crate) struct RequestRecording {
    pub(crate) slow: std::time::Duration,
    pub(crate) recall: std::time::Duration,
    pub(crate) server_id: Uuid,
    pub(crate) queue:
        tokio::sync::mpsc::Sender<sqlbuild_recall::records::models::ServerRequestFacts>,
    pub(crate) dropped: Arc<std::sync::atomic::AtomicU64>,
}

impl dagnet_server::health::types::RequestRecorder for RequestRecording {
    fn finish(timed: &TimedRequest<Self>, took: std::time::Duration) {
        let RequestRecording { slow, recall, .. } = timed.recording;
        if took < slow && took < recall {
            return;
        }
        let request = crate::health::main::_request_facts::request_facts(timed, took);
        if took >= slow {
            crate::health::main::_log_slow_request::log_slow_request(&request, &timed.timings);
        }
        if took >= recall && timed.recording.queue.try_send(request).is_err() {
            timed
                .recording
                .dropped
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
