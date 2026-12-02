<!-- generated-by: sqlbuild skills -->

# Model migrations

> Keep a renamed model's history, and keep its old name working for a while.

Online: https://sqlbuild.com/docs/concepts/models/migrations/

## Contents

- Declaring a migration
- Decisions
- Automatic discovery
- Old names
- Adapter support
- Previewing another target
- Details

Rename a model with `sqb rename stg_orders orders`. On the next build, SQLBuild moves the existing
table to the new name and carries on building it incrementally, so no history is lost and nothing is
backfilled. The old name keeps working as a view for 30 days.

```bash
sqb rename hourly_order_activity order_activity_by_hour
sqb plan
```

```text
Migrations (1)
└── order_activity_by_hour  migrate  dev.hourly_order_activity -> dev.order_activity_by_hour
    ├── compatibility  compatible
    ├── transfer  physical copy, promote by transactional rename
    └── old name  dev.hourly_order_activity
        ├── view  until 2026-11-06
        └── old table  archived
```

This matters most for incremental and snapshot models, whose history the source data may no longer
reproduce. Table and view models are rebuilt under the new name, but they keep their identity for
change detection, and their old name keeps working too. To rename a column instead, see
[Column migrations](column-migrations.md).

## Declaring a migration

[`sqb rename`](../../cli/rename.md) and `sqb mv` rename or move a model, update every reference to it,
and write `migrate_from` into the model's header. You can also write it yourself, naming the old
model:

```sql
MODEL (
  description "One row per order",
  materialized incremental,
  migrate_from stg_orders,
  cursor order_date,
  ...
);
```

Use `schema.name` when the old relation is in another schema of the same database.

On the next build, SQLBuild copies the old relation to the new name, records the move, and builds
the model incrementally from there. There is no first-run rebuild, and the rename alone causes no
`replay_on_change` replay. After the model builds, the old relation is archived and a view takes its
name (see [Old names](#old-names)).

A rename usually comes with other edits, such as a changed filter. The plan still recognises the
rename and lists the model as `Renamed` with its query diff. The query change follows the model's
own `replay_on_change`, and downstream models are not replayed because of the rename; see
[Replay decisions](../planning/replay-decisions.md).

Once the move is recorded, `migrate_from` has no further effect, and SQLBuild tells you it can be
removed. Keep it until every target that needs the move has built.

## Decisions

`sqb plan` shows the decision for every migration:

| Decision | Meaning |
|----------|---------|
| `migrate` | The new relation doesn't exist. Move the old one's data to it. |
| `done` | The move is already recorded. Nothing to do. |
| `redo` | The new relation exists with no build history and no recorded move. An interrupted migration leaves this. Move it again. |
| `superseded replace` | The new relation was the origin of the latest recorded move, for example after renaming a model back. Replace it with the newer data. |
| `forced replace` | The new relation has its own build history and `migrate_force true` is set. Replace it. |
| `conflict` | The new relation has its own build history. The build stops (`M103`) until you set `migrate_force true` or remove `migrate_from`. |
| `origin missing` | The old relation doesn't exist and no move was recorded, for example on a fresh target. The plan warns (`M102`) and the model builds fresh. |

On a target where the old name was never built, `origin missing` is normal. A target can ask for
confirmation or stop the build instead; see [Missing migration origins](#missing-migration-origins).

If SQLBuild built the old relation in this target but can't see it now, the build always stops with
`M102`: the connection may lack permission, or the relation was dropped outside SQLBuild. Restore
access, or remove `migrate_from` to build fresh on purpose.

The old and new relations must be compatible under the model's `on_schema_change` rules; otherwise
the build stops (`M104`). `migrate_force true` only affects the `conflict` case and is safe to leave
in the header.

Table and view models only see `migrate`, `done` and `origin missing`, because nothing is replaced.
`migrate_force` on a table or view model is a compile error. In `sqb plan --json`, their decision is
`renamed`.

### Missing migration origins

On a target that never built the old name, such as a fresh development schema, there is nothing to
move. The target's `missing_migration_origin` decides what the build does:

| Value | Behavior |
|-------|----------|
| `allow` | Default. The plan warns (`M102` for models, `M109` for columns) and the model builds as if `migrate_from` were absent. |
| `require_confirmation` | The build asks on a terminal and stops otherwise. Pass `--allow-missing-migration-origin` to confirm in a non-interactive run. |
| `deny` | The build stops with `M102` or `M109`. Use it where a missing origin means the wrong target or a lost table. |

```toml
[targets.prod]
missing_migration_origin = "deny"
```

`sqlbuild_local.toml` can set it for a target too. `sqb dbt run` and `sqb dbt build` follow it but
have no confirmation flag: they ask on a terminal and stop otherwise. In a non-interactive dbt run,
build the affected models with `sqb build --allow-missing-migration-origin` and leave them out of
the dbt selection, or set the target to `allow`.

## Automatic discovery

A model you rename by hand, without `migrate_from`, is still found when its logic is unchanged. If a
selected model has never been built and exactly one removed model has the same query and
configuration, SQLBuild migrates it automatically. Renamed upstream models are matched first, so a
renamed chain of models moves together.

Discovery never guesses. If more than one removed model matches, SQLBuild warns (`M107`) and builds
from scratch; declare `migrate_from` to choose. An explicit `migrate_from` always wins. Discovery
covers renames within the project's schemas; use `migrate_from` to move a model to another schema.

## Old names

A rename breaks every query outside the project that reads the old name: dashboards, notebooks,
other teams' jobs. So after the renamed model builds, SQLBuild archives the old relation and creates
a view at the old name that reads the new one. The view gets the privileges that were granted on the
old relation; nothing new is granted.

```text
Migrations (1)
└── daily_revenue  migrate  analytics.revenue -> analytics.daily_revenue
    ├── transfer  rebuild (table)
    └── old name  analytics.revenue
        ├── view  until 2026-10-28
        ├── columns  amount <- revenue
        ├── grants  copied from the old table
        └── old table  archived
```

If columns were renamed, the view shows them under their old names, for example
`SELECT order_id, revenue AS amount FROM analytics.daily_revenue`. Incremental and snapshot models
alias every recorded [column migration](column-migrations.md). A table or view
model that declares `migrate_from` can name old columns the same way, as
`revenue (migrate_from amount)`; this only aliases the column in the view.

The view expires after 30 days. Then [janitor](../../cli/janitor.md) drops it;
`sqb janitor --drop-old-name-view analytics.revenue` drops it earlier. Change the default for the
project, or turn views off with `false`:

```toml
[migrations]
old_name_views = "7d"
```

A model header overrides this with `old_name_view 7d` or `old_name_view false`. A move keeps the
retention it had when it was recorded.

No view is created when views are off, when the old relation wasn't built by SQLBuild, when another
model builds at the old name, or when the old name is itself a view from an earlier rename. The plan
then shows `left for janitor` and the reason, and janitor archives the old relation once it is no
longer part of the project.

### Privileges by adapter

| Adapter | Privileges copied to the view |
|---------|-------------------------------|
| Snowflake | `SHOW GRANTS` on the archive, replayed to roles and database roles, keeping `WITH GRANT OPTION`. `OWNERSHIP`, grants to shares, and privileges that don't apply to views are skipped |
| PostgreSQL | Table and column privileges, including grants to `PUBLIC` and `WITH GRANT OPTION`. The owner's own privileges are not copied |
| BigQuery | Table IAM role bindings from `INFORMATION_SCHEMA.OBJECT_PRIVILEGES`, replayed with `GRANT` |
| Databricks | Unity Catalog grants on the table that apply to views, such as `SELECT`. `OWN`, `MODIFY`, and inherited catalog or schema grants are skipped |
| SQL Server | Object and column permissions, including `DENY` and `WITH GRANT OPTION`, that apply to views |
| DuckDB, MotherDuck | No object privileges exist |

On BigQuery, a view reads its tables with the permissions of whoever queries it. A principal that
could read the old table also needs read access on the new one. SQLBuild doesn't grant it and
doesn't create authorized views; the build warns with `M118` and names the principals.

### Code inside the project

The view is for consumers outside the project. Project code must use the new name:

- Python nodes, hooks and loaders whose literal SQL names the old name fail with `P008`. SQL models
  that read it through `__ref` are unaffected, since `__ref` resolves the new name.
- A new model named like a live view stops the build with `M114`, which names the view and its
  expiry. Drop the view early with janitor, or choose another name.

## Adapter support

| Adapter | Copy | Promotion |
|---------|------|-----------|
| Snowflake | Zero-copy clone with `COPY GRANTS`. Transient → permanent is a physical copy, because Snowflake can't clone a transient table into a permanent one. | `ALTER TABLE … SWAP WITH` for an existing destination; rename for a missing one |
| BigQuery | `CREATE TABLE … CLONE`, or `CREATE TABLE … COPY` when BigQuery refuses the clone | Two renames; the destination is briefly missing between them, and an interrupted run recovers on retry |
| Databricks | `DEEP CLONE` | Two renames, as for BigQuery |
| PostgreSQL, SQL Server, DuckDB, MotherDuck | Physical copy | Renames and the migration record in one transaction |

## Previewing another target

`sqb plan --as <target>` compiles the project for another target, such as production, and shows its
migration decisions using your current connection. It only inspects; nothing is written.

## Details

- **Interrupted moves.** Staging and replaced tables use the [janitor](../../cli/janitor.md) archive
  format, so janitor deletes abandoned ones after `archive_retention_days`. Don't run janitor at the
  same time as a build in the same schema.
- **Step recovery.** On DuckDB, MotherDuck, PostgreSQL and SQL Server, archiving the old relation,
  creating the view and copying grants commit in one transaction. On Snowflake, BigQuery and
  Databricks, an interrupted step fails with `M117`; re-run the build to resume.
- **View privileges.** Column privileges copy to the matching column name (the old name when
  aliased). Once created, re-runs preserve any grants you added or revoked on the view.
- **PostgreSQL views.** SQLBuild re-points dependent views in the same transaction when a table is
  replaced (excluding materialized views). External views that read the old relation follow it into
  the archive; the build warns with `M115` so you can re-create them against the new name.
- **BigQuery views.** BigQuery cannot rename views, so an old view model is re-created under the
  archive name with its IAM bindings and dropped.
- **Deleted compatibility views.** A compatibility view dropped manually is not re-created; janitor
  records it as dropped.
- **Automatic discovery.** Discovery ignores the model's name, CTE/table aliases, comments,
  formatting, and storage-only settings, and matches only relations built by SQLBuild.
