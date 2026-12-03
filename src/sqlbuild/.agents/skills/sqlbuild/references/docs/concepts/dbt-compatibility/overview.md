<!-- generated-by: sqlbuild skills -->

# Using SQLBuild with dbt

> Run dbt and SQLBuild side by side with coordinated selection and SQLBuild models downstream.

Online: https://sqlbuild.com/docs/concepts/dbt-compatibility/overview/

Use the dbt compatibility bridge to coordinate dbt selections with SQLBuild-owned models downstream of their outputs.

SQLBuild reads the dbt manifest and drives the `dbt` CLI as a subprocess. dbt remains responsible for compiling and executing dbt-owned models; SQLBuild statically analyzes and executes only SQLBuild-owned models downstream. Change-aware execution is not supported by the bridge.

## Start with your existing dbt project

From inside your dbt project, run a `sqb dbt` command. Scope dbt work with familiar `--select` values, or omit selection to plan the whole project.

```bash
sqb dbt plan --select path:models/marts
```

The first time you do this, SQLBuild bootstraps itself. If there is no `sqlbuild_project.toml`, it reads your `dbt_project.yml` and profile and creates a minimal twin project in a `sqlbuild_project/` directory next to your dbt project. It reuses your dbt profile for the warehouse connection, so there are no separate credentials to configure.

```
my-workspace/
  analytics/                  # your existing dbt project, untouched
    dbt_project.yml
    models/
    target/
      manifest.json
  sqlbuild_project/           # created by SQLBuild
    sqlbuild_project.toml     # points at the dbt project, no models of its own
```

The generated `sqlbuild_project.toml` looks like this:

```toml
name = "analytics"
adapter = "snowflake"
default_target = "dev"

[dbt]
project_dir = "../analytics"
profiles_dir = "/Users/you/.dbt"
target_path = "../analytics/target"
target = "dev"

[connections.dev_dbt_profile]
source = "dbt_profile"
profile = "analytics"
target = "dev"

[targets.dev]
connection = "dev_dbt_profile"
database = "ANALYTICS"
schema = "analytics"
```

`source = "dbt_profile"` on the named connection tells SQLBuild to connect using your dbt
profile, so it talks to the same warehouse dbt does. The target references that connection and
remains authoritative for its database and schema.

`sqb dbt build --select path:models/marts` compiles the project, resolves the selection, runs the selected dbt models, then runs any SQLBuild models you have added against the dbt outputs.

## How it works

1. SQLBuild runs `dbt compile` to produce `manifest.json` with dbt model names and qualified tables.
2. SQLBuild resolves `--select` and `--exclude` against dbt with `dbt ls`, so dbt selectors like `state:modified` and `package:` work unchanged.
3. `sqb dbt plan`, `run`, and `build` run the selected dbt work first, then any downstream SQLBuild models.

### Flags

`sqb dbt` accepts the common dbt flags, such as `--select`, `--vars` and `--full-refresh`, and passes
any other dbt flag after `--`. See [`sqb dbt`](../../cli/dbt.md#flags) for how each flag is routed.

## Configuration

The generated project above is editable, and you can write `sqlbuild_project.toml` by hand. The `[dbt]` block accepts:

| Field | Description |
|-------|-------------|
| `project_dir` | Path to the dbt project root (where `dbt_project.yml` lives) |
| `profiles_dir` | Path to the directory containing `profiles.yml` |
| `target_path` | Path to dbt's `target/` directory (where `manifest.json` is written) |
| `target` | dbt target name override (optional) |

Paths can be absolute or relative to the SQLBuild project root.

## Prerequisites

- dbt installed and available on `PATH` as `dbt` (or set `DBT_EXECUTABLE` to the executable path)
- Both projects targeting the same warehouse and database/schema context

## Debugging

`sqb dbt debug` runs both projects' diagnostics: `dbt debug` (verifying the dbt project config and warehouse connection) followed by `sqb debug` (verifying the SQLBuild project config and connection).

```bash
sqb dbt debug
```

## On this topic

- [Selection](selection.md) - how `--select` and `--exclude` route work across both graphs.
- [Adding SQLBuild models](adding-sqlbuild-models.md) - optionally write SQLBuild models, tests, audits, and scenarios downstream of dbt.
