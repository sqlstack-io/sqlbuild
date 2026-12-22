use crate::person_login::_helpers::session::plain_origin::plain_origin;

use crate::person_login::_helpers::session::with_optional_session::with_optional_session;
use crate::person_login::models::{LoginHost, PersonClient, RunReader};

use std::io::Error;
use std::path::Path;

use dagnet_api::api::main::connect_key_client::connect_key_client;

/// Runs `read` with a reader for `server`: as `key` when given, otherwise as the saved session there, otherwise without credentials.
pub(crate) fn with_run_reader<T>(
    (host, release): (LoginHost, dagnet_api::api::models::ClientRelease),
    (server, ca): (&str, Option<&Path>),
    key: Option<&str>,
    read: impl AsyncFnOnce(&RunReader<'_>) -> Result<T, Error>,
) -> Result<T, Error> {
    let Some(key) = key else {
        return with_optional_session(host, (server, ca), async move |person, session| {
            read(&RunReader {
                host,
                person,
                session,
                keyed: false,
            })
            .await
        });
    };
    if ca.is_some() {
        let program = host.program;
        let key_env = host.key_env;
        return Err(Error::other(format!(
            "--ca-cert applies only to a {program} login session, and {key_env} is set"
        )));
    }
    let origin = plain_origin(server)?;
    let person = PersonClient {
        client: connect_key_client(&origin, key, release).map_err(Error::other)?,
        origin,
    };
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(read(&RunReader {
            host,
            person: &person,
            session: None,
            keyed: true,
        }))
}
