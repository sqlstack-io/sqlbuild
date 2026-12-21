//! A group whose members use project job commands.
use crate::declarations::models::JobDefinition;
pub type JobGroupDefinition = dagnet_server::groups::models::JobGroupDefinition<JobDefinition>;
