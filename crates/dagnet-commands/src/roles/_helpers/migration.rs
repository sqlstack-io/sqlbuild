use dagnet_store::migrations::models::{MigrationPlan, StorePlan};
use dagnet_store::store::errors::ControlError;

/// Plan and apply the store's migrations; a dry run never creates a missing SQLite file.
pub(crate) async fn store_migration(
    url: impl FnOnce() -> Result<String, ControlError>,
    apply: impl AsyncFnOnce(&str, bool) -> Result<StorePlan, ControlError>,
    dry_run: bool,
) -> Result<String, ControlError> {
    let url = url()?;
    if dry_run
        && let Some(path) = url
            .strip_prefix("sqlite://")
            .or((!url.contains("://")).then_some(url.as_str()))
        && !matches!(path, "" | ":memory:")
        && !std::path::Path::new(path).exists()
    {
        return Ok(format!("No control store at {path}: would create one.\n"));
    }
    let plan = apply(&url, dry_run).await?;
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
