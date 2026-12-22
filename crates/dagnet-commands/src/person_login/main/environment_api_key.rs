use std::io::Error;
/// The configured API key, when set; refused when it is blank or not UTF-8.
pub fn environment_api_key(variable: &str) -> Result<Option<String>, Error> {
    let Some(key) = std::env::var_os(variable) else {
        return Ok(None);
    };
    let key: String = key
        .into_string()
        .map_err(|_| Error::other(format!("{variable} must be UTF-8")))?;
    if key.trim().is_empty() {
        return Err(Error::other(format!("{variable} must not be blank")));
    }
    Ok(Some(key))
}
