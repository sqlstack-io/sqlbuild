use axum::http::{HeaderMap, header};
pub(in crate::api) fn browser_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut session = None;
    for header in headers.get_all(header::COOKIE) {
        let Ok(value) = header.to_str() else {
            return None;
        };
        for cookie in value.split(';') {
            let Some((cookie_name, value)) = cookie.trim().split_once('=') else {
                continue;
            };
            if cookie_name == name {
                if session.is_some() {
                    return None;
                }
                session = Some(value);
            }
        }
    }
    session
}
