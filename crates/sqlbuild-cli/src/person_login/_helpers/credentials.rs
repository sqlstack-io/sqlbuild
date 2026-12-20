//! Encode and decode sessions for the host.

use crate::person_login::constants::CREDENTIALS;
use crate::person_login::models::PersonCredential;

pub(crate) fn load(origin: &str) -> Result<Option<PersonCredential>, std::io::Error> {
    CREDENTIALS
        .load(origin)?
        .map(|value| {
            serde_json::from_str(&value).map_err(|_| {
                std::io::Error::other("stored CLI credential is invalid; run sqb logout")
            })
        })
        .transpose()
}

pub(crate) fn save(origin: &str, credential: &PersonCredential) -> Result<bool, std::io::Error> {
    let encoded = serde_json::to_string(credential)
        .map_err(|_| std::io::Error::other("could not encode the CLI credential"))?;
    CREDENTIALS.save(origin, &encoded)
}
