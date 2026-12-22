use crate::person_login::main::authorized::authorized;
use crate::person_login::main::rejection::rejection;
use crate::person_login::main::target_path::target_path;
use crate::person_login::models::RunReader;
use reqwest::{Method, StatusCode};
use std::io::{Error, ErrorKind};
use uuid::Uuid;
impl RunReader<'_> {
    /// The JSON answer to a GET of `rest` under the location target, or why there is none, naming `action`, such as "Reading runs"; a refusal for want of a permission is `PermissionDenied`.
    pub async fn get<T: serde::de::DeserializeOwned>(
        &self,
        (scope, rest): ((Uuid, &str), &[&str]),
        query: &[(&str, String)],
        action: &str,
    ) -> Result<T, Error> {
        let path = target_path(self.person, scope, rest)?;
        let request = match self.session {
            Some(credential) => authorized(self.person, Method::GET, &path, credential)?,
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
            let program = self.host.program;
            let key_env = self.host.key_env;
            return Err(Error::other(match (self.keyed, self.session) {
                (true, _) => format!("the server refused {key_env}"),
                (false, Some(_)) => {
                    format!("CLI session is unavailable or revoked; run {program} login again")
                }
                (false, None) => {
                    format!(
                        "the server reads runs only with credentials; set {key_env} or run {program} login"
                    )
                }
            }));
        }
        if response.status() == StatusCode::FORBIDDEN {
            let refusal = rejection(self.host.program, response, action).await;
            return Err(Error::new(ErrorKind::PermissionDenied, refusal.to_string()));
        }
        if !response.status().is_success() {
            return Err(rejection(self.host.program, response, action).await);
        }
        response
            .json()
            .await
            .map_err(|_| Error::other(format!("{action} failed: the server's answer is invalid")))
    }
}

use crate::person_login::constants::NODE_ERRORS_SHOWN;
use crate::person_login::types::RunViews;
/// The errors of the run's first failed nodes, or the refusal that withheld them.
pub(crate) async fn node_errors<V: RunViews>(
    reader: &RunReader<'_>,
    (scope, id): ((Uuid, &str), &str),
    nodes: &[V::Node],
) -> Result<(Vec<V::Failure>, Option<String>), Error> {
    let mut errors: Vec<V::Failure> = Vec::new();
    for node in nodes
        .iter()
        .filter_map(V::failed_key)
        .take(NODE_ERRORS_SHOWN)
    {
        let read = reader
            .get(
                (scope, &["runs", id, "nodes", node, "error"]),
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
