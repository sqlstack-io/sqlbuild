/// The host action for installation-wide security history, independent of user management.
pub trait AuditAccess: dagnet_auth::access::types::AccessAction + Send + Sync {
    fn audit_view() -> Self;
}
