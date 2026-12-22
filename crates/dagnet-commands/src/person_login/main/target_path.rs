use crate::person_login::models::PersonClient;
use uuid::Uuid;
/// Each segment is percent-encoded, so a target or node key cannot change the route.
pub fn target_path(
    client: &PersonClient,
    (location, target): (Uuid, &str),
    rest: &[&str],
) -> Result<String, std::io::Error> {
    let mut url = reqwest::Url::parse(&client.origin).map_err(std::io::Error::other)?;
    url.path_segments_mut()
        .map_err(|()| std::io::Error::other("invalid server origin"))?
        .pop_if_empty()
        .extend([
            "api",
            "control",
            "locations",
            &location.to_string(),
            "targets",
            target,
        ])
        .extend(rest);
    Ok(url.path().to_owned())
}
