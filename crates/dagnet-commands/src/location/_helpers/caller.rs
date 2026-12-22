//! Who `location republish` calls as: an API key over any transport, a saved HTTPS session, or no one where the server allows anonymous republish.

use std::io::Error;

use crate::person_login::models::LoginHost;
use dagnet_api::api::models::ClientRelease;
use dagnet_server::platform::main::republish::call_remote_republish::call_remote_republish;
use dagnet_server::platform::models::{RepublishCall, RepublishStatus};

use uuid::Uuid;

use crate::location::models::RepublishCaller;
use crate::person_login::main::call_republish::call_republish;

use crate::person_login::main::environment_api_key::environment_api_key;
/// The environment's API key when there is one, otherwise the saved `login` session, or no credentials without one.
pub(crate) fn republish_caller(
    host: LoginHost,
    server: String,
    ca: Option<std::path::PathBuf>,
) -> Result<RepublishCaller, Error> {
    let Some(key) = environment_api_key(host.key_env)? else {
        return Ok(RepublishCaller::Session { server, ca });
    };
    if ca.is_some() {
        return Err(Error::other(format!(
            "--ca-cert applies only to a {} login session, and {} is set",
            host.program, host.key_env
        )));
    }
    Ok(RepublishCaller::Key { server, key })
}

/// The republish after `call`, made as `caller`.
pub(crate) fn call_as(
    (host, release): (LoginHost, fn() -> ClientRelease),
    caller: &RepublishCaller,
    scope: (Uuid, &str),
    call: RepublishCall<'_>,
) -> Result<RepublishStatus, Error> {
    let status: Option<RepublishStatus> = match caller {
        RepublishCaller::Key { server, key } => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(call_remote_republish((server, key, release()), scope, call))
            .map_err(Error::other)?,
        RepublishCaller::Session { server, ca } => {
            call_republish(host, (server, ca.as_deref()), scope, call)?
        }
    };
    status.ok_or_else(|| Error::other("the server has no such republish request"))
}
