//! A saved person session, or no credentials where the server allows it, asks for a republish or reads one back; the server checks the permission.
use crate::person_login::_helpers::session::with_optional_session::with_optional_session;

use std::path::Path;

use dagnet_server::platform::models::{RepublishCall, RepublishStatus};

use uuid::Uuid;

use crate::person_login::main::authorized::authorized;
use crate::person_login::main::rejection::rejection;
use crate::person_login::main::target_path::target_path;
use crate::person_login::models::LoginHost;

pub fn call_republish(
    host: LoginHost,
    server: (&str, Option<&Path>),
    scope: (Uuid, &str),
    call: RepublishCall<'_>,
) -> Result<Option<RepublishStatus>, std::io::Error> {
    with_optional_session(host, server, async |client, credential| {
        let program = host.program;
        let key_env = host.key_env;
        let caller = |method: reqwest::Method, path: &str| match credential {
            Some(credential) => authorized(client, method, path, credential),
            None => Ok(client
                .client
                .request(method, format!("{}{path}", client.origin))),
        };
        let (request, action) = match call {
            RepublishCall::Request(request) => {
                let path = target_path(client, scope, &["republish"])?;
                let posted = caller(reqwest::Method::POST, &path)?;
                (posted.json(request), "request a republish from")
            }
            RepublishCall::Read { request_id, wait } => {
                let path = target_path(client, scope, &["republish", &request_id.to_string()])?;
                let read = caller(reqwest::Method::GET, &path)?;
                (read.query(&[("wait", wait)]), "read the republish from")
            }
        };
        let response = request
            .send()
            .await
            .map_err(|_| std::io::Error::other(format!("could not {action} the server")))?;
        if credential.is_none() && response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(std::io::Error::other(format!(
                "the server takes republish requests for this location only with credentials; set {key_env} or run {program} login"
            )));
        }
        if !response.status().is_success() {
            return Err(rejection(program, response, "Republish request").await);
        }
        response
            .json()
            .await
            .map_err(|_| std::io::Error::other("server returned an invalid republish status"))
    })
}
