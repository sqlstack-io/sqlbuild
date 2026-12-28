//! A saved person session can inspect published SQL without opening a project or warehouse.
use dagnet_commands::person_login::main::with_person_session::with_person_session;

use std::path::Path;

use sqlbuild_orchestration::snapshots::models::NodeSql;
use uuid::Uuid;

use crate::person_login::_helpers::transport;

pub(crate) fn read_node_sql(
    server: (&str, Option<&Path>, bool),
    (location, target, node): (Uuid, &str, &str),
) -> Result<Option<NodeSql>, std::io::Error> {
    if target.trim().is_empty() || node.trim().is_empty() {
        return Err(std::io::Error::other(
            "target and exact node key must not be blank",
        ));
    }
    with_person_session(
        crate::person_login::constants::LOGIN_HOST,
        server,
        async |client, credential| {
            transport::node_sql(client, credential, (location, target, node)).await
        },
    )
}
