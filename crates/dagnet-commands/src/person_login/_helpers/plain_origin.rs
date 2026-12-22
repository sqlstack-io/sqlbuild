/// `server`'s scheme, host and port, over HTTP or HTTPS.
pub(crate) fn plain_origin(server: &str) -> Result<String, std::io::Error> {
    let invalid = || std::io::Error::other("--server must be an http:// or https:// address");
    let url = reqwest::Url::parse(server).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(invalid());
    }
    Ok(url.origin().ascii_serialization())
}
