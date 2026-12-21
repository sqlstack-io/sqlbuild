/// Who reads a run's output: their audit context and person, the run as location, target and ID, and the server's default role.
pub type PersonRunRead<'a> = (
    (
        &'a dagnet_auth::credentials::models::AuditContext,
        uuid::Uuid,
    ),
    (uuid::Uuid, &'a str, uuid::Uuid),
    crate::api::models::DefaultRole,
);

/// The host permission required to read the complete text of a run.
pub trait OutputAccess: dagnet_auth::access::types::AccessAction + Send + Sync + 'static {
    fn view_evidence() -> Self;
}

/// Indexing output notifies the host's run and node status subscribers in the write transaction.
pub trait OutputProgress {
    const NOTIFICATIONS: &'static str;
    fn progress(run_id: uuid::Uuid) -> dagnet_store::store::models::ChangeKey;
}
