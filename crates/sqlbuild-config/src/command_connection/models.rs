//! A target's authored command-group warehouse.

/// One target's authored, unexpanded warehouse for a command group: the name `<group>_warehouse` gives and the warehouse `[targets.<target>.warehouses]` maps it to, with the file setting each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthoredWarehouse {
    /// The warehouse the name maps to, before `${...}` expansion.
    pub warehouse: String,
    /// The warehouse name, a key of `[targets.<target>.warehouses]`.
    pub name: String,
    pub target_name: String,
    /// The `WarehouseGroup` value, `build`, `query` or `sync`.
    pub group: String,
    /// The file that sets `<group>_warehouse`.
    pub file_name: String,
    /// The file whose `[targets.<target>.warehouses]` defines the name.
    pub warehouse_file: String,
}

impl AuthoredWarehouse {
    /// `<file> [targets.<target>] <group>_warehouse = "<name>"`.
    #[must_use]
    pub fn source(&self) -> String {
        format!(
            "{} [targets.{}] {}_warehouse = \"{}\"",
            self.file_name, self.target_name, self.group, self.name
        )
    }

    /// The template label of the warehouse the name maps to.
    #[must_use]
    pub fn context_label(&self) -> String {
        format!("targets.{}.warehouses.{}", self.target_name, self.name)
    }
}
