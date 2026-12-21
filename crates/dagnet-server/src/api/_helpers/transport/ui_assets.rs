use crate::api::constants::{UI_DOT_SEGMENTS, UI_DOUBLE_SLASH, UI_REFUSED_ENCODINGS};
pub(crate) fn canonical(path: &str) -> bool {
    let lowered = path.to_ascii_lowercase();
    !path.contains('\\')
        && !path.contains(UI_DOUBLE_SLASH)
        && !UI_REFUSED_ENCODINGS
            .iter()
            .any(|encoded| lowered.contains(encoded))
        && path
            .split('/')
            .all(|segment| !UI_DOT_SEGMENTS.contains(&segment))
}

pub(crate) fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
