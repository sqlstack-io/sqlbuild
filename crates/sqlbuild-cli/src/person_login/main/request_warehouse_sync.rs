//! A saved person session asks a location to read the warehouse now; the server checks the target.
use dagnet_commands::person_login::main::with_person_session::with_person_session;

use std::path::Path;

use uuid::Uuid;

use crate::person_login::_helpers::transport;

pub(crate) fn request_warehouse_sync(
    server: (&str, Option<&Path>, bool),
    (location, target): (Uuid, &str),
) -> Result<bool, std::io::Error> {
    with_person_session(
        crate::person_login::constants::LOGIN_HOST,
        server,
        async |client, credential| {
            transport::warehouse_sync(
                client,
                credential,
                (location, target),
                "Requested from the CLI",
            )
            .await
        },
    )
}
