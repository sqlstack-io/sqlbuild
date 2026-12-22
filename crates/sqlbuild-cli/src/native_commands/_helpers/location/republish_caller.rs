//! Who `sqb location republish` calls as: an API key over any transport, a saved HTTPS session, or no one where the server allows anonymous republish.

use std::io::Error;

use dagnet_server::platform::main::republish::call_remote_republish::call_remote_republish;
use dagnet_server::platform::models::{RepublishCall, RepublishStatus};
use sqlbuild_orchestration::releases::main::client_release::client_release;

use uuid::Uuid;

use crate::native_commands::constants::API_KEY_VARIABLE;
use crate::native_commands::models::RepublishCaller;
use dagnet_commands::person_login::main::call_republish::call_republish;

/// `SQLBUILD_API_KEY`, when set; refused when it is blank or not UTF-8.
pub(crate) fn environment_api_key() -> Result<Option<String>, Error> {
    let Some(key) = std::env::var_os(API_KEY_VARIABLE) else {
        return Ok(None);
    };
    let key: String = key
        .into_string()
        .map_err(|_| Error::other(format!("{API_KEY_VARIABLE} must be UTF-8")))?;
    if key.trim().is_empty() {
        return Err(Error::other(format!(
            "{API_KEY_VARIABLE} must not be blank"
        )));
    }
    Ok(Some(key))
}

/// The environment's API key when there is one, otherwise the saved `sqb login` session, or no credentials without one.
pub(crate) fn republish_caller(
    server: String,
    ca: Option<std::path::PathBuf>,
) -> Result<RepublishCaller, Error> {
    let Some(key) = environment_api_key()? else {
        return Ok(RepublishCaller::Session { server, ca });
    };
    if ca.is_some() {
        return Err(Error::other(format!(
            "--ca-cert applies only to a sqb login session, and {API_KEY_VARIABLE} is set"
        )));
    }
    Ok(RepublishCaller::Key { server, key })
}

/// The republish after `call`, made as `caller`.
pub(crate) fn call_as(
    caller: &RepublishCaller,
    scope: (Uuid, &str),
    call: RepublishCall<'_>,
) -> Result<RepublishStatus, Error> {
    let status: Option<RepublishStatus> = match caller {
        RepublishCaller::Key { server, key } => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(call_remote_republish(
                (server, key, client_release()),
                scope,
                call,
            ))
            .map_err(Error::other)?,
        RepublishCaller::Session { server, ca } => call_republish(
            crate::person_login::constants::LOGIN_HOST,
            (server, ca.as_deref()),
            scope,
            call,
        )?,
    };
    status.ok_or_else(|| Error::other("the server has no such republish request"))
}
