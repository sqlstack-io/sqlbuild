use std::sync::{Arc, Mutex, atomic::AtomicU16};

use serde_json::Value;

pub(crate) use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::store_test_types::Backend;

pub(crate) struct CredentialTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_hash_length: usize,
}

pub(crate) struct AdministratorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_administrators: usize,
}

pub(crate) struct AdministratorRecoveryTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_recoveries: usize,
}

pub(crate) struct AuditTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_page_length: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct AuditWebhookReceiver {
    pub(crate) requests: Arc<Mutex<Vec<Value>>>,
    pub(crate) status: Arc<AtomicU16>,
}

pub(crate) struct AuditRetentionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_retained: i64,
}

pub(crate) struct CustomRoleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_after_removal: serde_json::Value,
}

/// The first administrator, and a member holding the published support role.
pub(crate) struct RoleFixture {
    pub(crate) context: dagnet_auth::credentials::models::AuditContext,
    pub(crate) location_id: uuid::Uuid,
    pub(crate) administrator: dagnet_auth::credentials::models::IssuedSession,
    pub(crate) member: dagnet_auth::credentials::models::IssuedSession,
    pub(crate) member_id: uuid::Uuid,
}

pub(crate) struct ProjectRoleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_before: Result<&'static str, &'static str>,
    pub(crate) expected_after: Result<&'static str, &'static str>,
}

pub(crate) struct RefusalRolesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Nodes the member's own role grants view on, beside run.adhoc on `orders`.
    pub(crate) viewed_nodes: &'static [&'static str],
    pub(crate) refused_node: &'static str,
    pub(crate) expected_refusal: &'static str,
}

pub(crate) struct RolesFileTestCase {
    pub(crate) description: &'static str,
    pub(crate) text: &'static str,
    pub(crate) expected_compiled: Result<(Value, Vec<&'static str>), &'static str>,
}

pub(crate) struct UnreadableJobToggleTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// The nodes the member may toggle; the schedule's job writes only `customers`.
    pub(crate) nodes: &'static [&'static str],
    /// The forms an earlier release left the stored job in; none leaves it readable.
    pub(crate) earlier_forms: &'static [&'static str],
    /// Pause, resume, then reset to the published default.
    pub(crate) expected_outcomes: [Result<bool, &'static str>; 3],
    pub(crate) expected_statuses: [&'static str; 3],
}

/// A location token rotated with an overlap on one store backend.
pub(crate) struct TokenOverlapTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How long the token has left when it is rotated.
    pub(crate) remaining: chrono::Duration,
    pub(crate) overlap_minutes: i64,
    /// How long after the rotation the old token stops: the overlap, or the token's remaining life if shorter.
    pub(crate) expected_old_token_lasts: chrono::Duration,
}

pub(crate) struct DecisionMatrixTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_matrix: &'static str,
}

/// One person or anonymous caller of the decision matrix, with the ambient role the server gives the request.
pub(crate) struct MatrixSubject {
    pub(crate) label: String,
    pub(crate) principal: uuid::Uuid,
    pub(crate) default_role: dagnet_server::api::models::DefaultRole,
}

pub(crate) struct DiscoveredViewTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The nodes the member's custom role may view.
    pub(crate) viewed_nodes: &'static [&'static str],
    /// Who reads the sets back: the member whose role views only `orders`, or an administrator.
    pub(crate) reader: fn(&RoleFixture) -> uuid::Uuid,
    /// Each set read back with its node keys.
    pub(crate) expected_sets: Vec<(&'static str, Vec<&'static str>)>,
}
