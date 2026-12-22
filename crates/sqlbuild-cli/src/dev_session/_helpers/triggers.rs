//! The ready card's trigger summary.

use dagnet_server::dev_events::models::DevEvent;
use dagnet_server::scheduler::models::TriggerStatus;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::declarations::models::TriggerRecord;

use crate::dev_session::constants::TRIGGERS_UNREADABLE;
use dagnet_commands::dev_screen::models::ScreenMessage;

/// One read of the triggers after a publication: the ready card's summary, or a warning, and whether the read is failing after it. A failed read keeps the last summary and warns once until a read succeeds again, so a read the store refuses never stops `sqb dev`.
pub(crate) fn feed_triggers(
    failing: bool,
    listed: Result<Vec<TriggerRecord>, ControlError>,
) -> (Vec<ScreenMessage>, bool) {
    match listed {
        Ok(triggers) => (
            vec![ScreenMessage::Triggers(trigger_summary(&triggers))],
            false,
        ),
        Err(error) => (
            (!failing)
                .then(|| {
                    ScreenMessage::Child(DevEvent::Warning {
                        title: TRIGGERS_UNREADABLE.to_owned(),
                        detail: format!(
                            "{error}; the trigger summary updates once the triggers can be read"
                        ),
                    })
                })
                .into_iter()
                .collect(),
            true,
        ),
    }
}

/// `41 paused`, `3 running · 38 paused` or `none`.
pub(crate) fn trigger_summary(triggers: &[TriggerRecord]) -> String {
    let paused: usize = triggers
        .iter()
        .filter(|trigger| trigger.status == TriggerStatus::Paused)
        .count();
    let running: usize = triggers.len() - paused;
    match (running, paused) {
        (0, 0) => "none".to_owned(),
        (0, paused) => format!("{paused} paused"),
        (running, 0) => format!("{running} running"),
        (running, paused) => format!("{running} running \u{b7} {paused} paused"),
    }
}
