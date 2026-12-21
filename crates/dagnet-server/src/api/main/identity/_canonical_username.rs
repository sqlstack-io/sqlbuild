use crate::api::constants::PROXY_USERNAME_CHARS;
/// The username a proxy reports, trimmed and lowercased, when it is a valid username.
pub(in crate::api) fn canonical_username(raw: &str) -> Option<String> {
    let username = raw.trim().to_ascii_lowercase();
    let mut characters = username.chars();
    let valid = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && characters.all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || matches!(character, '.' | '_' | '@' | '+' | '-')
        })
        && username.len() <= PROXY_USERNAME_CHARS;
    valid.then_some(username)
}
