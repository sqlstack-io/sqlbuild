//! Encode and decode sessions for the host.

use crate::person_login::models::LoginHost;
use crate::person_login::models::PersonCredential;

pub(crate) fn load(
    host: LoginHost,
    origin: &str,
) -> Result<Option<PersonCredential>, std::io::Error> {
    let program = host.program;
    host.credentials
        .load(origin)?
        .map(|value| {
            serde_json::from_str(&value).map_err(|_| {
                std::io::Error::other(format!(
                    "stored CLI credential is invalid; run {program} logout"
                ))
            })
        })
        .transpose()
}

pub(crate) fn save(
    host: LoginHost,
    origin: &str,
    credential: &PersonCredential,
) -> Result<bool, std::io::Error> {
    let encoded = serde_json::to_string(credential)
        .map_err(|_| std::io::Error::other("could not encode the CLI credential"))?;
    host.credentials.save(origin, &encoded)
}
