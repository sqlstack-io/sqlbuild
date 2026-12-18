//! Authorization decisions for one person, scope or row, and the security audit they write.

pub(crate) mod authorize_listed_nodes;
pub(crate) mod authorize_listing;
pub(crate) mod authorize_person;
pub(crate) mod begin_authorized;
pub(crate) mod decide_person_grants;
pub(crate) mod decide_person_scopes;
pub(crate) mod denial_detail;
pub(crate) mod deny_authorization;
pub(crate) mod holds_target_in;
pub(crate) mod person_holds_target;
pub mod read_security_audit;
pub(crate) mod refuse_unknown;
pub(crate) mod row_in_target;
