use crate::person_login::models::{LoginHost, PersonCredential};
pub fn load_credential(
    host: LoginHost,
    origin: &str,
) -> Result<Option<PersonCredential>, std::io::Error> {
    crate::person_login::_helpers::session::credentials::load(host, origin)
}
