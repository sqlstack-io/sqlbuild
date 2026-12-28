//! The principal a person is signed in as with `sqb login`, read from local credentials only.
use dagnet_commands::person_login::main::load_credential::load_credential;

use std::path::Path;

use chrono::Utc;
use dagnet_server::api::main::transport::parse_origin_with::parse_origin_with;

use crate::person_login::_helpers::build_sync::configured_location;

/// `principal:<id>` of an unexpired session for the configured server; None when not signed in. Only local credentials are read, so a plain-HTTP server needs no consent here.
pub fn signed_in_principal(project_dir: &Path) -> Result<Option<String>, std::io::Error> {
    let Some((server, _)) = configured_location(project_dir)? else {
        return Ok(None);
    };
    let origin: String = parse_origin_with(&server, "CLI", true).map_err(std::io::Error::other)?;
    let Some(credential) = load_credential(crate::person_login::constants::LOGIN_HOST, &origin)?
    else {
        return Ok(None);
    };
    Ok((credential.identity.expires_at > Utc::now())
        .then(|| format!("principal:{}", credential.identity.principal_id)))
}
