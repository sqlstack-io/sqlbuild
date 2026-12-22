use crate::dev_session::models::DevRoles;
use dagnet_cli::dev_stop::models::{DevEnd, StopSwitch};
use dagnet_store::store::errors::ControlError;
use std::collections::HashMap;
use std::future::Future;
use tokio::task::{Id, JoinError};
/// A role's end as `JoinSet::join_next_with_id` reports it; `None` when no role was left.
type RoleEnd = Option<Result<(Id, Result<(), ControlError>), JoinError>>;

impl DevRoles {
    /// Run `role`; a `label` such as `UI server` gives it a `Stopped UI server` line.
    pub fn spawn(
        &mut self,
        label: Option<&'static str>,
        role: impl Future<Output = Result<(), ControlError>> + Send + 'static,
    ) {
        let id: Id = self.tasks.spawn(role).id();
        if let Some(label) = label {
            self.labels.insert(id, label);
        }
    }
}

/// Why the session ends when a role ended by itself: before ready it did not start, after it failed.
pub(crate) fn role_ended(
    switch: &StopSwitch,
    not_started: impl FnOnce(String) -> DevEnd,
    joined: RoleEnd,
    labels: &HashMap<Id, &'static str>,
) -> DevEnd {
    let reason: String = match joined {
        None => "every service stopped".to_owned(),
        Some(Ok((id, Ok(())))) => format!(
            "the {} stopped unexpectedly",
            labels.get(&id).copied().unwrap_or("platform maintenance")
        ),
        Some(Ok((_, Err(ControlError::Invalid(message))))) => message,
        Some(Ok((_, Err(error)))) => error.to_string(),
        Some(Err(error)) => format!("a service crashed: {error}"),
    };
    if switch.is_ready() {
        return DevEnd::Failed { reason };
    }
    not_started(reason)
}
