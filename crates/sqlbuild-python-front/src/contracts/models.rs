//! The roles a target's connections play.

/// Which of a target's connections a caller resolves: the writer's, or a role's own named one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionRole {
    /// `connection`: models, tests, audits, snapshots and SQLBuild's own tables.
    Writer,
    /// `catalog_connection`: reads of the location history.
    Catalog,
    /// `loader_connection`: every write of a load or loader to its destination.
    Loader,
}

impl ConnectionRole {
    /// The target field naming this role's own connection; the writer has none.
    pub fn field(self) -> Option<&'static str> {
        match self {
            Self::Writer => None,
            Self::Catalog => Some("catalog_connection"),
            Self::Loader => Some("loader_connection"),
        }
    }

    /// The role `name` spells (`writer`, `catalog` or `loader`), `None` for any other text.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "writer" => Some(Self::Writer),
            "catalog" => Some(Self::Catalog),
            "loader" => Some(Self::Loader),
            _ => None,
        }
    }
}
