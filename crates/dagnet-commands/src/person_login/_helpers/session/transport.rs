use crate::person_login::models::{PersonClient, PersonCredential};

use crate::person_login::main::authorized::authorized;
use dagnet_auth::credentials::models::SessionIdentity;

pub(crate) async fn current(
    program: &str,
    client: &PersonClient,
    credential: &PersonCredential,
) -> Result<SessionIdentity, std::io::Error> {
    let response = authorized(
        client,
        reqwest::Method::GET,
        "/api/auth/session",
        credential,
    )?
    .send()
    .await
    .map_err(|_| std::io::Error::other("could not verify the CLI session with the server"))?;
    if !response.status().is_success() {
        return Err(std::io::Error::other(format!(
            "CLI session is unavailable or revoked; run {program} login again"
        )));
    }
    response
        .json()
        .await
        .map_err(|_| std::io::Error::other("server returned an invalid person identity"))
}

pub(crate) async fn revoke(
    client: &PersonClient,
    credential: &PersonCredential,
) -> Result<(), std::io::Error> {
    let response = authorized(
        client,
        reqwest::Method::POST,
        "/api/auth/logout",
        credential,
    )?
    .send()
    .await
    .map_err(|_| std::io::Error::other("remote session revocation could not be confirmed"))?;
    if response.status().is_success() || response.status() == reqwest::StatusCode::UNAUTHORIZED {
        Ok(())
    } else {
        Err(std::io::Error::other(
            "remote session revocation could not be confirmed",
        ))
    }
}
