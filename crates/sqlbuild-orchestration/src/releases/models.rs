//! What the server records when it refuses a location's release.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The server's newest refusal of a location that runs another SQLBuild release than the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReleaseRefusal {
    pub refused_at: DateTime<Utc>,
    /// The refusal the location received, naming both releases.
    pub reason: String,
}
