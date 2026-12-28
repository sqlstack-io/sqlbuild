//! A saved person session reads past runs' results for a command's run selectors; reading changes nothing.
use dagnet_commands::person_login::main::resolve_origin::resolve_origin;
use dagnet_commands::person_login::main::with_person_session::with_person_session;

use std::path::Path;

use sqlbuild_orchestration::runs::models::PastRunsRead;
use uuid::Uuid;

use crate::person_login::_helpers::transport;

/// What each run `ids` names did in the location and target, read with the saved session for `server`, over plain HTTP only with `allow_http_login`.
pub(crate) fn read_past_runs(
    (server, ca, allow_http_login): (&str, Option<&Path>, bool),
    (location, target): (Uuid, &str),
    ids: &[String],
) -> Result<PastRunsRead, std::io::Error> {
    resolve_origin(server, allow_http_login)?;
    with_person_session(
        crate::person_login::constants::LOGIN_HOST,
        (server, ca),
        async |client, credential| {
            transport::past_runs(client, credential, (location, target), ids).await
        },
    )
}
