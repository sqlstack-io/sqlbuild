<!-- generated-by: sqlbuild skills -->

# sqb scenario

> Run end-to-end scenario tests locally with DuckDB or against the warehouse.

Online: https://sqlbuild.com/docs/cli/scenario/

Run end-to-end scenario tests locally in DuckDB or against the warehouse. See
[Scenarios](../concepts/scenarios.md) for authoring details.

## sqb scenario test

```bash
sqb scenario test [flags]
```

### Flags

| Flag | Description |
| --- | --- |
| `--select`, `-s`, `--exclude` | Select or exclude by scenario name, `.sql` path, or folder (absolute or relative to `tests/scenarios/`) |
| `--run-on auto\|local\|warehouse` | Override `scenario_run_on` ([Where scenarios run](#where-scenarios-run)) |
| `--retain` | Keep scenario warehouse artifacts (incompatible with `--run-on local`; local runs always keep `local.duckdb`) |
| `--scenario-namespace NAMESPACE` | Isolate warehouse artifacts for parallel CI runs (overrides env/config) |
| `--since <ref>` | Run only scenarios affected since `<ref>` (`@base` reads `[git] base_ref`) |
| `--explain` | Show where each scenario runs and why (plus `--since` reasons) |
| `--inspect` | Show where each selected scenario would run and why, without connecting or running it; with `--json` or `--json-output`, as the document [`sqb test --inspect`](test.md#inspect-the-plan) writes |
| `--concurrency N` | Run up to `N` scenarios concurrently (default: project `concurrency`) |
| `--scenario-timeout <duration>` | Per-scenario warehouse timeout (e.g. `10m`, or `disabled`; not applied to local runs) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `query_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |
| `--verbose`, `--json` | Show passing expectations and full refusal details; emit structured JSON |

### Affected scenarios (`--since`)

`--since <ref>` uses the same rules as [`sqb test --since`](test.md#run-only-affected-tests),
selecting scenarios whose own file, executed models/seeds/sources/functions/audits/declarations,
mocked fixture column schemas, or [project-wide inputs](test.md#project-wide-inputs)
changed. Shares the cached base compile with `sqb test --since` when using the default target and
no `--vars`. A project whose discovery reads files beside it lists them in `[git] since_include`
([files outside the project](test.md#files-outside-the-project)).

### Where scenarios run

| `--run-on` | Behavior |
| --- | --- |
| `auto` (default) | Runs locally in DuckDB when SQLBabel converts all SQL (including fixtures); falls back to the warehouse otherwise |
| `local` | Runs locally only; unconvertible scenarios are skipped (`NOT_RUN=`), written to `target/scenario-refusals.txt`, and exit `2` when nothing failed |
| `warehouse` | Runs against the configured warehouse |

Precedence: `--run-on` -> target `scenario_run_on` -> `[settings] scenario_run_on` -> `auto`.

### Output and runtime artifacts

Output format, grouped refusal summaries, [statement summaries](test.md#statement-summary),
`--json` schema (`run_on`, `refusals`, `since`, `statements`, `execution.scenario_namespace`), and
[exit codes](test.md#exit-codes) (`0` pass, `1` fail/timeout, `2` not run) match
[`sqb test`](test.md#output).

Runtime artifacts are written to `target/run/scenarios/<scenario_name>/` (`cleanup/`, `fixtures/`,
`sql/models/`, `expectations/`, plus `local/` and `local.duckdb` for local runs). See
[Parallel CI runs](../concepts/scenarios.md#parallel-ci-runs) for namespace configuration.

```bash
sqb scenario test
sqb scenario test --select revenue --run-on local
sqb scenario test --select daily_revenue_minimal --retain
sqb scenario test --since origin/main --explain
```
