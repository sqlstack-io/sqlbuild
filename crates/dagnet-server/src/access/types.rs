/// The host action for installation-wide security history, independent of user management.
pub trait AuditAccess: dagnet_auth::access::types::AccessAction + Send + Sync {
    fn audit_view() -> Self;
}

/// Read project role descriptions from the snapshot in the authorized transaction.
pub trait RoleDescriptions: dagnet_auth::access::types::AccessAction {
    fn descriptions(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: uuid::Uuid,
    ) -> impl Future<
        Output = Result<
            (
                dagnet_store::store::models::ControlTransaction,
                std::collections::BTreeMap<String, String>,
            ),
            dagnet_store::store::errors::ControlError,
        >,
    > + Send;
}
