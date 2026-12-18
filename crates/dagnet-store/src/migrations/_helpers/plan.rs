//! The versions, checksums and migration plans a schema gives a store.

use crate::migrations::_helpers::refusal::{Refusal, refusal};
use crate::migrations::constants::HISTORY_COMPLETE;
use crate::migrations::models::{Component, Migration, MigrationPlan, Schema};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use dagnet_core::digest::main::sha256_hex::sha256_hex;

/// The history version a store reaches before its components: the history's baseline plus one per migration.
pub(crate) fn current_version(schema: &Schema<'_>) -> i64 {
    after(schema.baseline_version, schema.migrations)
}

/// The version `component` has once its migrations have run.
pub(crate) fn component_version(schema: &Schema<'_>, component: &Component<'_>) -> i64 {
    after(current_version(schema), component.migrations)
}

fn after(baseline: i64, migrations: &[Migration]) -> i64 {
    baseline + i64::try_from(migrations.len()).unwrap_or(i64::MAX - baseline)
}

/// What opening `store`, whose recorded history `(checksum, version)` is `recorded`, does to its history.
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
    let baseline_checksums = if matches!(store, ControlStore::Postgres(_)) {
        schema.postgres_baseline_checksums
    } else {
        schema.sqlite_baseline_checksums
    };
    let version = match version {
        Some(version) => version,
        None if baseline_checksums.contains(&checksum) => baseline,
        None => return Err(refusal(store, baseline, Refusal::OlderThanBaseline)),
    };
    if version < baseline {
        return Err(refusal(store, baseline, Refusal::OlderThanBaseline));
    }
    let part = "schema";
    let plan = plan_between(
        store,
        (version, current),
        (schema.migrations, baseline),
        part,
    )?;
    match plan {
        MigrationPlan::Current { .. } if matches!(recorded, Some((_, None))) => {
            Ok(upgrade_from(plan, version))
        }
        MigrationPlan::Current { .. } if checksum != HISTORY_COMPLETE => Err(refusal(
            store,
            baseline,
            Refusal::Mismatch {
                part: part.into(),
                version,
            },
        )),
        plan => Ok(plan),
    }
}

/// What opening `store` does to `component`, whose recorded `(checksum, version)` is `recorded`; `None` until the store first records it.
pub(crate) fn component_plan(
    store: &ControlStore,
    recorded: Option<(&str, i64)>,
    schema: &Schema<'_>,
    component: &Component<'_>,
) -> Result<MigrationPlan, ControlError> {
    let current = component_version(schema, component);
    let recorded = recorded.filter(|(_, version)| *version >= current_version(schema));
    let Some((checksum, version)) = recorded else {
        let from = current_version(schema);
        return plan_between(store, (from, current), (component.migrations, from), "")
            .map(|plan| upgrade_from(plan, from));
    };
    let part = format!("{} schema", component.name);
    let baseline = current_version(schema);
    let plan = plan_between(
        store,
        (version, current),
        (component.migrations, baseline),
        &part,
    )?;
    let postgres = matches!(store, ControlStore::Postgres(_));
    if matches!(plan, MigrationPlan::Current { .. })
        && checksum != component_digest(component, postgres)
    {
        return Err(refusal(
            store,
            baseline,
            Refusal::Mismatch { part, version },
        ));
    }
    Ok(plan)
}

/// The plan from `version` to `current` through `migrations`, which start after `baseline`, or why a newer or older store is refused.
fn plan_between(
    store: &ControlStore,
    (version, current): (i64, i64),
    (migrations, baseline): (&[Migration], i64),
    part: &str,
) -> Result<MigrationPlan, ControlError> {
    if version > current {
        let part = part.to_owned();
        return Err(refusal(
            store,
            baseline,
            Refusal::Newer {
                part,
                version,
                current,
            },
        ));
    }
    if version < baseline {
        return Err(refusal(store, baseline, Refusal::OlderThanBaseline));
    }
    if version == current {
        return Ok(MigrationPlan::Current { version });
    }
    let pending = &migrations[usize::try_from(version - baseline).unwrap_or(0)..];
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

/// `plan` as an upgrade from `from`, even with no migrations: the store records the component for the first time.
fn upgrade_from(plan: MigrationPlan, from: i64) -> MigrationPlan {
    match plan {
        MigrationPlan::Current { version } => MigrationPlan::Upgrade {
            from,
            to: version,
            names: Vec::new(),
        },
        plan => plan,
    }
}

/// The checksum of `component`'s leading statements, template and indexes for PostgreSQL when `postgres`, whatever line endings Git used.
pub(crate) fn component_digest(component: &Component<'_>, postgres: bool) -> String {
    let leading = (component.leading_statements)(postgres).join(";\n");
    sha256_hex(
        format!("{leading}\n{}\n{}", component.schema, component.indexes)
            .replace("\r\n", "\n")
            .as_bytes(),
    )
}
