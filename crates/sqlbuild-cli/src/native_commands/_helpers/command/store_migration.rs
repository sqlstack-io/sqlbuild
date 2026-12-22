//! `sqb server migrate`: plan and apply the control store's numbered migrations.

use dagnet_store::migrations::models::{MigrationPlan, StorePlan};
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::control_store::main::open_store::open_store;
use sqlbuild_orchestration::store_migrations::main::migrate_store::migrate_store;
use sqlbuild_orchestration::store_migrations::main::plan_store_migration::plan_store_migration;

use crate::native_commands::_helpers::command::decision::{
    control_database, control_database_variable,
};
use dagnet_commands::argv::main::flag::flag;

use dagnet_commands::terminal::main::finish_lost_stdout::finish_lost_stdout;
use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::constants::OPENING_STORE;
use crate::server_config::main::read_server_config::read_server_config;
use dagnet_commands::argv::models::{Namespace, Stream};

/// Run `sqb server migrate` on `runtime` and return its exit code.
pub(crate) fn run_store_migration(namespace: &Namespace, runtime: &tokio::runtime::Runtime) -> i32 {
    drop(write_output(&[(Stream::Stderr, OPENING_STORE)]));
    match runtime.block_on(store_migration(
        namespace,
        flag(namespace, "control_dry_run"),
    )) {
        Ok(report) => {
            let lost = write_output(&[(Stream::Stdout, &report)]);
            let exit_code = finish_lost_stdout(lost.as_ref(), 0);
            if exit_code == 0 {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Control store migration completed successfully\n",
                )]));
            }
            exit_code
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Control store migration failed: {error}\n"),
            )]));
            1
        }
    }
}

/// Plan and apply the store's migrations; a dry run never creates a missing SQLite file.
async fn store_migration(namespace: &Namespace, dry_run: bool) -> Result<String, ControlError> {
    let config = read_server_config(namespace)?;
    let url = control_database(
        namespace,
        &control_database_variable(namespace, &config.server),
    )?;
    if dry_run
        && let Some(path) = url
            .strip_prefix("sqlite://")
            .or((!url.contains("://")).then_some(url.as_str()))
        && !matches!(path, "" | ":memory:")
        && !std::path::Path::new(path).exists()
    {
        return Ok(format!("No control store at {path}: would create one.\n"));
    }
    let store = open_store(&url).await?;
    let plan = plan_store_migration(&store).await?;
    if !dry_run {
        migrate_store(&store).await?;
    }
    Ok(describe(&plan, dry_run))
}

/// The plan as lines for a person: what would happen with `--dry-run`, what happened without it.
fn describe(plan: &StorePlan, dry_run: bool) -> String {
    let upgrade = if dry_run { "would migrate" } else { "migrated" };
    let pending = plan.components.iter().any(
        |(_, component)| matches!(component, MigrationPlan::Upgrade { names, .. } if !names.is_empty()),
    );
    let mut lines = if pending && matches!(plan.history, MigrationPlan::Current { .. }) {
        String::new()
    } else {
        describe_history(&plan.history, dry_run)
    };
    for (name, component) in &plan.components {
        if let MigrationPlan::Upgrade { from, to, names } = component
            && !names.is_empty()
        {
            lines.push_str(&format!(
                "The control store's {name} schema {upgrade} from version {from} to {to}:\n{}",
                names
                    .iter()
                    .map(|name| format!("  {name}\n"))
                    .collect::<String>()
            ));
        }
    }
    lines
}

/// The history's plan as lines for a person.
fn describe_history(plan: &MigrationPlan, dry_run: bool) -> String {
    let (create, upgrade, record) = if dry_run {
        ("would create", "would migrate", "would record")
    } else {
        ("created", "migrated", "recorded")
    };
    match plan {
        MigrationPlan::Create { version } => {
            format!("The control store is empty: {create} schema version {version}.\n")
        }
        MigrationPlan::Current { version } => {
            format!("The control store is at schema version {version}: nothing to migrate.\n")
        }
        MigrationPlan::Upgrade { from, to, names } if names.is_empty() => format!(
            "The control store's schema is version {from} without a recorded version: \
             {record} version {to}.\n"
        ),
        MigrationPlan::Upgrade { from, to, names } => format!(
            "The control store {upgrade} from schema version {from} to {to}:\n{}",
            names
                .iter()
                .map(|name| format!("  {name}\n"))
                .collect::<String>()
        ),
    }
}
