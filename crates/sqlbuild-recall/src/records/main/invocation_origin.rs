//! `invocation_origin`: whether a SQLBuild server, an integration, a CI system or a person ran an invocation.

use crate::records::constants::{
    CI_DISABLED_VALUES, CI_ENVIRONMENT_VARIABLES, CI_ORIGIN, INTEGRATION_ORIGIN, LOCAL_ORIGIN,
    ORCHESTRATED_ORIGIN, SQLBUILD_INTEGRATION_NAME,
};

/// `orchestrated` when the external context names the SQLBuild integration, `integration` for any other external context, `ci` when `environment` names a CI system, else `local`.
#[must_use]
pub fn invocation_origin(
    external_context: Option<&str>,
    environment: impl Fn(&str) -> Option<String>,
) -> &'static str {
    if let Some(context) = external_context {
        let integration: Option<String> = match serde_json::from_str::<serde_json::Value>(context) {
            Ok(value) => value
                .pointer("/integration/name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
            // A context that isn't JSON still came from an integration; it names none.
            Err(_) => None,
        };
        return if integration.as_deref() == Some(SQLBUILD_INTEGRATION_NAME) {
            ORCHESTRATED_ORIGIN
        } else {
            INTEGRATION_ORIGIN
        };
    }
    let set = |name: &str| {
        environment(name).is_some_and(|value| {
            let value: String = value.trim().to_ascii_lowercase();
            !value.is_empty() && !CI_DISABLED_VALUES.contains(&value.as_str())
        })
    };
    if CI_ENVIRONMENT_VARIABLES.iter().any(|name| set(name)) {
        CI_ORIGIN
    } else {
        LOCAL_ORIGIN
    }
}
