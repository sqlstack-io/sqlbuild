use crate::person_login::models::{PersonClient, PersonCredential};
use reqwest::header::{AUTHORIZATION, HeaderValue};
pub fn authorized(
    client: &PersonClient,
    method: reqwest::Method,
    path: &str,
    credential: &PersonCredential,
) -> Result<reqwest::RequestBuilder, std::io::Error> {
    let mut authorization = HeaderValue::from_str(&format!("Session {}", credential.bearer))
        .map_err(|_| std::io::Error::other("stored CLI credential is invalid"))?;
    authorization.set_sensitive(true);
    Ok(client
        .client
        .request(method, format!("{}{path}", client.origin))
        .header(AUTHORIZATION, authorization))
}
