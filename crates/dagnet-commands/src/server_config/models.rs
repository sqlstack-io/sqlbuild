//! Each section of `server.toml`; a flag given on the command line overrides the file.

use dagnet_cli::server_config::models::{OutputSection, RetentionSection, ServerSection};

use dagnet_server::api::models::OidcAuthentication;
use dagnet_server::api::models::TrustedProxyAuthentication;

use dagnet_server::launchers::models::Launchers;

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    #[serde(default)]
    pub server: ServerSection,
    #[serde(default)]
    pub retention: RetentionSection,
    #[serde(default)]
    pub output: OutputSection,
    pub oidc: Option<OidcAuthentication>,
    pub trusted_proxy: Option<TrustedProxyAuthentication>,
    #[serde(default)]
    pub launchers: Launchers,
}
