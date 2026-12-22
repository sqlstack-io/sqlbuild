//! Flags the configuration file replaced, each with the section that now holds its settings.

pub(super) const REPLACED_SERVER_FLAGS: [(&str, &str, &str); 3] = [
    (
        "control_launchers",
        "--launchers",
        "[[launchers.docker]] or [[launchers.local]]",
    ),
    ("control_oidc_config", "--oidc-config", "[oidc]"),
    (
        "control_trusted_proxy_config",
        "--trusted-proxy-config",
        "[trusted_proxy]",
    ),
];

/// Added to the control database variable's name, the variable naming a file that holds the URL instead.
pub const CONTROL_URL_FILE_SUFFIX: &str = "_FILE";
