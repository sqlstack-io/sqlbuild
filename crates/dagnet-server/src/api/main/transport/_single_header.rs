use axum::http::HeaderMap;
pub(in crate::api) fn single_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let Ok(value) = values.next()?.to_str() else {
        return None;
    };
    values.next().is_none().then_some(value)
}
