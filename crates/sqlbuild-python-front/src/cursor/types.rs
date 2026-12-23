//! Cursor window shapes handed to SQLLoad.

/// A run's cursor window as SQLLoad's typed flags: the start and end timestamps, then the start and end integers, each as text.
pub type SqlloadWindow = (
    (Option<String>, Option<String>),
    (Option<String>, Option<String>),
);
