use crate::evidence::models::RunRecallScope;
use dagnet_auth::access::models::PermissionScope;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::models::ControlTransaction;
/// Who read, what kind of read, and which run: the key of an audited repeated read.
pub(crate) type AuditKey = (String, String, uuid::Uuid);

/// The run's transaction and scope, plus the deciding context and granted scope of a sensitive read.
pub type RunRecallRead<A> = (
    ControlTransaction,
    RunRecallScope,
    Option<(AuditContext, PermissionScope<A>)>,
);
