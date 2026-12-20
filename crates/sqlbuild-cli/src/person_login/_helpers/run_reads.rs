//! Run lists, run details and run logs read as an API key, the saved `sqb login` session, or no one where the server opens run reads; the server decides what each may see.

use sqlbuild_orchestration::releases::main::client_release::client_release;
use std::io::{Error, ErrorKind};
use std::path::Path;

use dagnet_api::api::main::connect_key_client::connect_key_client;
use reqwest::{Method, StatusCode};
use sqlbuild_orchestration::runs::models::{RunNodeFailure, RunNodeRecord};
use uuid::Uuid;

use crate::person_login::_helpers::transport;
use crate::person_login::constants::{FAILED_NODE, NODE_ERRORS_SHOWN};
use crate::person_login::models::{PersonClient, RunReader};

/// Runs `read` with a reader for `server`: as `key` when given, otherwise as the saved session there, otherwise without credentials.
pub(crate) fn with_run_reader<T>(
    (server, ca): (&str, Option<&Path>),
    key: Option<&str>,
    read: impl AsyncFnOnce(&RunReader<'_>) -> Result<T, Error>,
) -> Result<T, Error> {
    let Some(key) = key else {
        return transport::with_optional_session((server, ca), async move |person, session| {
            read(&RunReader {
                person,
                session,
                keyed: false,
            })
            .await
        });
    };
    if ca.is_some() {
        return Err(Error::other(
            "--ca-cert applies only to a sqb login session, and SQLBUILD_API_KEY is set",
        ));
    }
    let origin = transport::plain_origin(server)?;
    let person = PersonClient {
        client: connect_key_client(&origin, key, client_release()).map_err(Error::other)?,
        origin,
    };
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(read(&RunReader {
            person: &person,
            session: None,
            keyed: true,
        }))
}

impl RunReader<'_> {
    /// The JSON answer to a GET of `rest` under the location target, or why there is none, naming `action`, such as "Reading runs"; a refusal for want of a permission is `PermissionDenied`.
    pub(crate) async fn get<T: serde::de::DeserializeOwned>(
        &self,
        (scope, rest): ((Uuid, &str), &[&str]),
        query: &[(&str, String)],
        action: &str,
    ) -> Result<T, Error> {
        let path = transport::target_path(self.person, scope, rest)?;
        let request = match self.session {
            Some(credential) => transport::authorized(self.person, Method::GET, &path, credential)?,
            None => self
                .person
                .client
                .get(format!("{}{path}", self.person.origin)),
        };
        let response =
            request.query(query).send().await.map_err(|_| {
                Error::other(format!("{action} failed: could not reach the server"))
            })?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(Error::other(match (self.keyed, self.session) {
                (true, _) => "the server refused SQLBUILD_API_KEY",
                (false, Some(_)) => "CLI session is unavailable or revoked; run sqb login again",
                (false, None) => {
                    "the server reads runs only with credentials; set SQLBUILD_API_KEY or run sqb login"
                }
            }));
        }
        if response.status() == StatusCode::FORBIDDEN {
            let refusal = transport::rejection(response, action).await;
            return Err(Error::new(ErrorKind::PermissionDenied, refusal.to_string()));
        }
        if !response.status().is_success() {
            return Err(transport::rejection(response, action).await);
        }
        response
            .json()
            .await
            .map_err(|_| Error::other(format!("{action} failed: the server's answer is invalid")))
    }
}

/// The errors of the run's first failed nodes, or the refusal that withheld them.
pub(crate) async fn node_errors(
    reader: &RunReader<'_>,
    (scope, id): ((Uuid, &str), &str),
    nodes: &[RunNodeRecord],
) -> Result<(Vec<RunNodeFailure>, Option<String>), Error> {
    let mut errors: Vec<RunNodeFailure> = Vec::new();
    for node in nodes
        .iter()
        .filter(|node| node.status == FAILED_NODE)
        .take(NODE_ERRORS_SHOWN)
    {
        let read = reader
            .get(
                (
                    scope,
                    &["runs", id, "nodes", node.node_key.as_str(), "error"],
                ),
                &[],
                "Reading the node's error",
            )
            .await;
        match read {
            Ok(error) => errors.push(error),
            Err(refusal) if refusal.kind() == ErrorKind::PermissionDenied => {
                return Ok((errors, Some(refusal.to_string())));
            }
            Err(error) => return Err(error),
        }
    }
    Ok((errors, None))
}
