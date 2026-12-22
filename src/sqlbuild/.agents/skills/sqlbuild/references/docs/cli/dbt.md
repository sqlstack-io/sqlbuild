<!-- generated-by: sqlbuild skills -->

# sqb dbt

> Coordinate dbt and SQLBuild projects.

Online: https://sqlbuild.com/docs/cli/dbt/

Orchestrate dbt and SQLBuild together. Each subcommand runs dbt first, then SQLBuild, with
selection logic across both graphs. dbt remains responsible for dbt-owned models; SQLBuild
validates and executes SQLBuild-owned models downstream. See
[Using SQLBuild with dbt](../concepts/dbt-compatibility/overview.md) for setup and
[Selection](../concepts/dbt-compatibility/selection.md) for cross-graph selectors.

## Subcommands

### `sqb dbt plan`

Preview combined dbt and SQLBuild work without executing:

```bash
sqb dbt plan [--select <selector>...] [--exclude <selector>...] [--json] [--verbose]
```

### `sqb dbt run`

Run dbt models first, then SQLBuild models:

```bash
sqb dbt run [--select <selector>...] [--exclude <selector>...]
```

### `sqb dbt build`

Build dbt models first (including dbt tests), then SQLBuild models with audits:

```bash
sqb dbt build [--select <selector>...] [--exclude <selector>...]
```

`sqb dbt run` and `sqb dbt build` reject `--json` with `C238` before dbt starts; use
`sqb dbt plan --json` for machine-readable output.

### `sqb dbt debug`

Run `dbt debug` followed by `sqb debug`:

```bash
sqb dbt debug [--no-connection]
```

### `sqb dbt init`

Create (or preview) a SQLBuild twin project pointing at an existing dbt project:

```bash
sqb dbt init [--project-dir <path>] [--profiles-dir <path>] [--profile <name>] \
  [--target <name>] [--sqb-output-dir <path>] [--dry-run] [--overwrite] [--skip-dbt-debug]
```

## Plan safety policies

After dbt finishes, `sqb dbt run` and `sqb dbt build` apply the same plan safety policies as
[`sqb build`](build.md) before any SQLBuild model runs (migrations, compatibility views,
`execution_limits.max_models`, snapshot full-refresh policy, `table_type_downgrade`,
`time_travel_retention_decrease`, and `missing_migration_origin`). `sqb dbt` has no `--allow-*`
flags: confirmation policies prompt on a terminal and refuse non-interactively (leaving completed
dbt work in place and running no SQLBuild models). Build the affected SQLBuild models with
`sqb build` and its allow flag, or adjust the target policy.

## Flags

Place declared flags **before** `--`; any other raw dbt flag goes **after** `--` and is forwarded
verbatim to `dbt` (placing a flag on the wrong side errors):

```bash
sqb dbt build --select path:models/marts --full-refresh -- --log-level debug
```

| Flag | Routed to | Notes |
| --- | --- | --- |
| `--select`, `-s`, `--exclude` | dbt + SQLBuild | Cross-graph resolution ([Selection](../concepts/dbt-compatibility/selection.md)) |
| `--vars` | dbt **and** SQLBuild | JSON object shared by `{{ var('k') }}` in dbt and `@@k` in SQLBuild; overrides config vars |
| `--full-refresh` | dbt **and** SQLBuild | Each side applies its own model-level `full_refresh false` opt-outs |
| `--threads` | dbt (`--threads`) and SQLBuild (`--concurrency`) | |
| `--event-time-start`, `--event-time-end` | dbt and SQLBuild (`--start-cursor-ts` / `--end-cursor-ts`) | Must be passed together; cannot combine with `--start-cursor-ts` / `--end-cursor-ts` |
| `--target`, `--project-dir`, `--profiles-dir`, `--profile`, `--target-path`, `--state`, `--indirect-selection`, `--defer` | dbt | Standard dbt options |
| `--sqb-project-dir` | SQLBuild | SQLBuild's project directory, since `--project-dir` goes to dbt; place it before `dbt`: `sqb --sqb-project-dir sqlbuild_project dbt plan --project-dir dbt_project` |
| `--start-cursor-ts`, `--end-cursor-ts`, `--start-cursor-int`, `--end-cursor-int`, `--defer-to` | SQLBuild | `plan`, `run`, and `build` |
| `--fail-fast` | SQLBuild | `run` and `build` only |

## Configuration and warehouses

Configure `[dbt]` in `sqlbuild_project.toml` — see
[Using SQLBuild with dbt](../concepts/dbt-compatibility/overview.md#configuration).

SQLBuild-owned work in `sqb dbt plan`, `run`, and `build` uses the target's `build_warehouse`
([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)); dbt uses the
warehouse from its profile. `sqb dbt` does not accept `--warehouse`.
