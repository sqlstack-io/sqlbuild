//! SQLBuild's names for the grant decision's types over its own actions.

use crate::authorization::models::Action;

/// A permission scope over SQLBuild's actions.
pub(crate) type PermissionScope = dagnet_auth::access::models::PermissionScope<Action>;

/// One grant of a SQLBuild project role.
pub(crate) type RoleGrant = dagnet_auth::access::models::RoleGrant<Action>;

pub(crate) type RoleOverviewGrant = dagnet_server::access::models::RoleOverviewGrant<Action>;
pub(crate) type RoleOverview = dagnet_server::access::models::RoleOverview<RoleOverviewGrant>;
