<!-- generated-by: sqlbuild skills -->

# Selection and staleness

> How selection interacts with --changed, stale upstreams, and missing dependencies.

Online: https://sqlbuild.com/docs/concepts/planning/selection-and-staleness/

When you select part of the project with `--select`, SQLBuild runs only what you selected—it does
not silently pull unselected upstreams into the build.

## Default builds vs. `--changed`

By default, `sqb build` runs every selected resource even when its definition is unchanged.
`--full-refresh` also applies only to the selected models.

Pass `--changed` to run only selected models and seeds that changed since their last recorded run,
plus their downstream dependents:

```bash
sqb plan --changed                         # preview what --changed would run
sqb build --changed                        # default: definition changes, reach=job
sqb build --changed=definition,source_data # also run when source freshness changed
sqb build --changed --reach all            # propagate past other scheduled jobs
```

- **What counts as changed:** `definition` (SQL, config, hooks, contract, a called function, or an
  attached audit) is the CLI default; add `source_data` to react to
  [source freshness](source-freshness.md) changes (scheduled jobs with
  `settings = { changed = true }` include `source_data` by default). Configure project defaults in
  `[changes]` in [`sqlbuild_project.toml`](../project-configuration.md#changes).
- **What `--reach` controls:** `--reach job` (default) stops propagating downstream at a model
  owned by another triggered job (schedule, calendar, or sensor). `--reach all` builds every
  downstream model in the selection.
- **Unselected changed upstreams:** `--changed` checks the ancestry of your selection. If an
  unselected upstream has an unbuilt definition change, or was rebuilt with a new definition since
  the selected model last ran, the selected model runs. If an upstream was rebuilt with new data
  only (no definition change), downstream models stay skipped unless `source_data` is counted.

See [`sqb build --changed`](../../cli/build.md#building-only-what-changed) for the full list of
always-run conditions and limitations.

## Stale upstreams outside the selection

A scoped selection does not add unselected upstreams to the plan. Pass `--selection-diagnostics` to
warn when a selected model would build on an unselected model or seed whose definition changed:

```bash
sqb plan --select fact_orders --selection-diagnostics
```

```
Warnings (1)
└── fact_orders
    ├── selected model 'fact_orders' will build on 1 stale upstream(s) not selected for rebuild:
    ├──     - stg_orders
    └──     rebuild the closure to refresh them: --select +fact_orders
```

Select the closure (`--select +fact_orders`) to rebuild `stg_orders` and everything between it and
`fact_orders`.

## Missing upstreams

If a selected model reads an upstream model or seed that does not exist in the target yet, planning
fails with `S301` and offers concrete fixes: defer to another target with `--defer-to`, copy it
with `sqb clone`, or include upstreams with `+`. See
[`sqb plan`](../../cli/plan.md#missing-upstream-dependencies).
