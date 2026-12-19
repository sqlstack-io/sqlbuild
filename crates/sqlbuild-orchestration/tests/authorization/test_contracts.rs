//! Credential contracts compiled within the credential owner.

#[path = "helpers.rs"]
pub(crate) mod helpers;
#[path = "locations/helpers.rs"]
pub(crate) mod location_helpers;
#[path = "matrix/extended/helpers.rs"]
pub(crate) mod matrix_extended;
#[path = "matrix/helpers.rs"]
pub(crate) mod matrix_helpers;
#[path = "roles/helpers.rs"]
pub(crate) mod role_helpers;
#[path = "test_administrators.rs"]
mod test_administrators;
#[path = "test_audit.rs"]
mod test_audit;
#[path = "test_audit_retention.rs"]
mod test_audit_retention;
#[path = "test_contract.rs"]
mod test_contract;
#[path = "test_custom_roles.rs"]
mod test_custom_roles;
#[path = "test_decision_matrix.rs"]
mod test_decision_matrix;
#[path = "passwords/test_contract.rs"]
mod test_passwords;
#[path = "test_project_roles.rs"]
mod test_project_roles;
#[path = "test_recovery.rs"]
mod test_recovery;
#[path = "sessions/test_contract.rs"]
mod test_sessions;
#[path = "test_types.rs"]
pub(crate) mod test_types;
