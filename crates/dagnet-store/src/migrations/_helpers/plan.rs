//! The version, checksum and migration plan a schema gives a store.

use crate::migrations::_helpers::refusal::{Refusal, refusal};
use crate::migrations::models::{MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use dagnet_core::digest::main::sha256_hex::sha256_hex;

/// The version `schema` creates: its baseline plus one per migration.
pub(crate) fn current_version(schema: &Schema<'_>) -> i64 {
    schema.baseline_version
        + i64::try_from(schema.migrations.len()).unwrap_or(i64::MAX - schema.baseline_version)
}

/// What opening `store`, whose recorded `(checksum, version)` is `recorded`, does with `schema`.
pub(crate) fn migration_plan(
    store: &ControlStore,
    recorded: Option<(&str, Option<i64>)>,
    schema: &Schema<'_>,
) -> Result<MigrationPlan, ControlError> {
    let baseline = schema.baseline_version;
    let current = current_version(schema);
    let Some((checksum, version)) = recorded else {
        return Ok(MigrationPlan::Create { version: current });
    };
    let postgres = matches!(store, ControlStore::Postgres(_));
    let baseline_checksums = if postgres {
        schema.postgres_baseline_checksums
    } else {
        schema.sqlite_baseline_checksums
    };
    let version = match version {
        Some(version) => version,
        None if baseline_checksums.contains(&checksum) => baseline,
        None => return Err(refusal(store, baseline, Refusal::OlderThanBaseline)),
    };
    if version > current {
        return Err(refusal(
            store,
            baseline,
            Refusal::Newer { version, current },
        ));
    }
    if version < baseline {
        return Err(refusal(store, baseline, Refusal::OlderThanBaseline));
    }
    if version == current && !matches!(recorded, Some((_, None))) {
        return if checksum == schema_digest(schema, postgres) {
            Ok(MigrationPlan::Current { version })
        } else {
            Err(refusal(store, baseline, Refusal::Mismatch { version }))
        };
    }
    let pending = &schema.migrations[usize::try_from(version - baseline).unwrap_or(0)..];
    Ok(MigrationPlan::Upgrade {
        from: version,
        to: current,
        names: pending
            .iter()
            .zip(version + 1..)
            .map(|(migration, number)| format!("{number:04}_{}", migration.name))
            .collect(),
    })
}

/// The checksum of `schema`'s leading statements, template and indexes for PostgreSQL when `postgres`, whatever line endings Git used.
pub(crate) fn schema_digest(schema: &Schema<'_>, postgres: bool) -> String {
    let leading = (schema.leading_statements)(postgres).join(";\n");
    sha256_hex(
        format!("{leading}\n{}\n{}", schema.schema, schema.indexes)
            .replace("\r\n", "\n")
            .replace("{prefix}", schema.prefix)
            .as_bytes(),
    )
}
