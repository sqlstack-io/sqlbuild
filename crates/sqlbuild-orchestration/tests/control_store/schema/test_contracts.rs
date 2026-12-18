//! Control-store schema contracts for SQLite and PostgreSQL.

#[path = "helpers.rs"]
pub(crate) mod helpers;
#[path = "test_crash_recovery.rs"]
mod test_crash_recovery;
#[path = "test_first_open.rs"]
mod test_first_open;
#[path = "test_foreign_key_indexes.rs"]
mod test_foreign_key_indexes;
#[path = "test_schema_components.rs"]
mod test_schema_components;
#[path = "test_store_migrations.rs"]
mod test_store_migrations;
#[path = "test_store_upgrade.rs"]
mod test_store_upgrade;
#[path = "test_types.rs"]
pub(crate) mod test_types;
