use crate::person_login::constants::REQUEST_SECONDS;
use crate::person_login::models::PersonClient;
use dagnet_api::tls::main::client_builder::client_builder;
use reqwest::header::HeaderValue;
use std::path::Path;
use std::time::Duration;
pub fn connect(origin: &str, ca: Option<&Path>) -> Result<PersonClient, std::io::Error> {
    let mut builder = client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(REQUEST_SECONDS))
        .default_headers(
            [(
                reqwest::header::ORIGIN,
                HeaderValue::from_str(origin).map_err(std::io::Error::other)?,
            )]
            .into_iter()
            .collect(),
        );
    if let Some(ca) = ca {
        builder = builder.add_root_certificate(
            reqwest::Certificate::from_pem(&std::fs::read(ca)?)
                .map_err(|_| std::io::Error::other("could not read the trusted CA certificate"))?,
        );
    }
    Ok(PersonClient {
        client: builder
            .build()
            .map_err(|_| std::io::Error::other("could not initialize the HTTPS client"))?,
        origin: origin.into(),
    })
}
