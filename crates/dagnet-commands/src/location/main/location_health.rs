use crate::argv::main::{flag::flag, text::text};
use crate::argv::models::{Namespace, Stream};
use crate::terminal::main::write_output::write_output;
use serde_json::json;
use uuid::Uuid;
/// `location health`: 0 when healthy, 1 when anything failed or is down, 2 when unanswered, 3 while starting.
pub fn location_health<S: serde::Serialize>(
    namespace: &Namespace,
    token: &str,
    read: impl FnOnce(&tokio::runtime::Runtime, (&str, &str), Uuid, &str) -> Result<S, String>,
    health_exit_code: fn(S, bool) -> i32,
) -> i32 {
    drop(write_output(&[(
        Stream::Stderr,
        "Checking location health...\n",
    )]));
    match (|| -> Result<_, String> {
        let location_id: Uuid = text(namespace, "location_id")
            .unwrap_or_default()
            .parse()
            .map_err(|_| "location ID must be a UUID".to_owned())?;
        let target = text(namespace, "target").unwrap_or_default();
        if target.trim().is_empty() {
            return Err("target must not be blank".into());
        }
        let bearer = match std::env::var(token) {
            Ok(bearer) if !bearer.trim().is_empty() => bearer,
            _ => return Err(format!("{token} must contain the location's credential")),
        };
        let server_url = text(namespace, "location_server_url").unwrap_or_default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        let state = read(&runtime, (&server_url, &bearer), location_id, &target)?;
        Ok((location_id, target, state))
    })() {
        Ok((location_id, target, state)) => {
            let document = json!({"location_id": location_id, "target": target, "state": state});
            drop(write_output(&[
                (Stream::Stdout, &format!("{document}\n")),
                (Stream::Stderr, "Location health checked successfully\n"),
            ]));
            health_exit_code(state, flag(namespace, "location_allow_starting"))
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Location health check failed: {error}\n"),
            )]));
            2
        }
    }
}
