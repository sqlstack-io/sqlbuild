//! Operator warnings sign-in setups print on stderr; an untrusted peer's header values are never printed.

use std::net::SocketAddr;

/// Warns when service keys can reach a network listener over plain HTTP: no origin, or an `http://` one.
pub(crate) fn warn_plain_http_keys(address: SocketAddr, origin: Option<&str>) {
    if address.ip().is_loopback() || origin.is_some_and(|origin| origin.starts_with("https://")) {
        return;
    }
    eprintln!(
        "warning: the server accepts service account keys on {address} over plain HTTP, so a key \
         sent there crosses the network unencrypted; terminate TLS in front of this listener and \
         give scripts its https:// URL"
    );
}
