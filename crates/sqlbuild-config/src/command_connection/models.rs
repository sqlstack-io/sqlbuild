//! A named warehouse as a setting or `--warehouse` chose it.

/// The warehouse a name means on one target, unexpanded, with where the name was chosen and the file defining it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthoredWarehouse {
    /// The warehouse the name maps to, before `${...}` expansion.
    pub warehouse: String,
    /// The warehouse name, a key of `[targets.<target>.warehouses]`.
    pub name: String,
    pub target_name: String,
    /// The file whose `[targets.<target>.warehouses]` defines the name.
    pub warehouse_file: String,
    /// What chose the name, such as `sqlbuild_project.toml [targets.dev] build_warehouse = "large"` or `--warehouse large`.
    pub source: String,
}

impl AuthoredWarehouse {
    /// What chose the name.
    #[must_use]
    pub fn source(&self) -> String {
        self.source.clone()
    }

    /// The template label of the warehouse the name maps to.
    #[must_use]
    pub fn context_label(&self) -> String {
        format!("targets.{}.warehouses.{}", self.target_name, self.name)
    }
}
