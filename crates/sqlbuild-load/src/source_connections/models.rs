//! A source connection setting written as a template, and whether its value was known when it was checked.

/// One setting of a source connection whose text holds a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplatedSetting {
    /// The connection's name.
    pub connection: String,
    /// The setting's key in the connection.
    pub key: String,
    /// The setting's text as written, such as `${ENV:LAKE_VOLUME}`.
    pub template: String,
    /// Whether the value it reads was known; an unknown one, such as an unset variable, is checked when the load connects.
    pub resolved: bool,
}
