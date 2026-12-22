use crate::person_login::_helpers::session::credentials;
use crate::person_login::main::connect::connect;
use crate::person_login::models::LoginHost;
use crate::person_login::models::{PersonClient, PersonCredential};
use dagnet_server::api::main::transport::parse_origin_with::parse_origin_with;
use std::path::Path;
/// Runs one request with the saved credential for `server`, failing when nobody is signed in.
pub fn with_person_session<T>(
    host: LoginHost,
    (server, ca): (&str, Option<&Path>),
    request: impl AsyncFnOnce(&PersonClient, &PersonCredential) -> Result<T, std::io::Error>,
) -> Result<T, std::io::Error> {
    let origin = parse_origin_with(server, "CLI", false).map_err(std::io::Error::other)?;
    let program = host.program;
    let credential = credentials::load(host, &origin)?
        .ok_or_else(|| std::io::Error::other(format!("not signed in; run {program} login")))?;
    let client = connect(&origin, ca)?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(request(&client, &credential))
}
