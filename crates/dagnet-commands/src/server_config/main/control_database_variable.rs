use crate::argv::main::text::text;
use crate::argv::models::Namespace;
use dagnet_cli::server_config::models::ServerSection;

/// The variable naming the control database: `--database-env`, then `[server] database_env`.
pub fn control_database_variable(
    namespace: &Namespace,
    server: &ServerSection,
    default_variable: &str,
) -> String {
    text(namespace, "control_database_env")
        .or_else(|| server.database_env.clone())
        .unwrap_or_else(|| default_variable.into())
}
