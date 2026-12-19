//! Whether a command that selects from a past run took its cursor window from that run.

use sqlbuild_orchestration::runs::constants::WINDOW_CURSOR_SETTINGS;

use crate::argv::main::given_setting_dests::given_setting_dests;

/// Whether `inherited`, `typed` with a past run's settings, sets a cursor window `typed` itself does not.
#[must_use]
pub fn inherited_window(typed: &[String], inherited: &[String]) -> bool {
    let windowed = |command: &[String]| {
        given_setting_dests(command)
            .unwrap_or_default()
            .iter()
            .any(|dest| WINDOW_CURSOR_SETTINGS.contains(&dest.as_str()))
    };
    windowed(inherited) && !windowed(typed)
}
