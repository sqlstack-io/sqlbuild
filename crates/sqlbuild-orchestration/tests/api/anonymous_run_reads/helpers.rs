//! A password-login server for anonymous run reads, and the GET a script or the CLI sends it.

use reqwest::header;

use dagnet_server::api::models::{ApiAuthentication, HumanLogin};

use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::credentials::models::IssuedSession;

/// A password-login server, so a request without credentials meets the sign-in guard.
pub(crate) fn authentication() -> ApiAuthentication {
    ApiAuthentication {
        login: HumanLogin::Password("https://control.example.com".into()),
        ..ApiAuthentication::default()
    }
}

/// No credentials at all.
pub(crate) fn no_credentials(_: &IssuedSession) -> Vec<(&'static str, String)> {
    Vec::new()
}

/// `session` as a signed-in browser sends it.
pub(crate) fn session_cookie(session: &IssuedSession) -> Vec<(&'static str, String)> {
    vec![
        ("cookie", format!("__Host-sqb-session={}", session.bearer)),
        ("x-sqb-csrf", session.csrf.clone()),
    ]
}

/// A GET of `url` naming the server as a script would, with `extra` headers.
pub(crate) async fn read_as(url: &str, extra: &[(&str, String)]) -> reqwest::Response {
    extra
        .iter()
        .fold(
            client_builder()
                .build()
                .expect("HTTP client")
                .get(url)
                .header(header::HOST, "control.example.com")
                .header(header::ORIGIN, "https://control.example.com"),
            |request, (name, value)| request.header(*name, value.as_str()),
        )
        .send()
        .await
        .expect("read request")
}
