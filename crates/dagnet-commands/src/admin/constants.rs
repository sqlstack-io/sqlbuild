/// An admin command committed, and its result didn't reach stdout.
pub(crate) const ADMIN_DELIVERY_FAILED: &str =
    "Control administration result delivery failed; changes may already be committed\n";
/// How a table shows a value that is absent.
pub const NO_VALUE: &str = "-";

/// The trigger changes that take `--cursor`, `--event`, and `--catch-up` or `--skip`, by their `kind`.
pub(crate) const SET_CURSOR_CHANGE: &str = "set_cursor";

pub(crate) const SKIP_EVENT_CHANGE: &str = "skip_event";

pub(crate) const ENABLE_CHANGE: &str = "enable";

pub(crate) const RESET_DEFAULT_CHANGE: &str = "reset_default";
