//! A group whose members use project job commands.
use crate::declarations::models::JobWork;
pub type JobDefinition = dagnet_server::declarations::models::JobDefinition<JobWork>;
pub type JobGroupDefinition = dagnet_server::groups::models::JobGroupDefinition<JobDefinition>;
