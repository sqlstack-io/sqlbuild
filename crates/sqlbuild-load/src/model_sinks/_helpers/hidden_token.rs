//! A MotherDuck connection string with its token hidden, for messages.

/// The option that carries a MotherDuck access token in a connection string.
const TOKEN_OPTION: &str = "motherduck_token";

/// `options`, the `&`-separated options after a MotherDuck database's `?`, with a `motherduck_token` value replaced by `***`.
pub(crate) fn hidden_token(options: &str) -> String {
    let mut shown: Vec<String> = Vec::new();
    for option in options.split('&') {
        shown.push(match option.split_once('=') {
            Some((key, _)) if key.eq_ignore_ascii_case(TOKEN_OPTION) => format!("{key}=***"),
            _ => option.to_owned(),
        });
    }
    shown.join("&")
}
