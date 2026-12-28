<!-- generated-by: sqlbuild skills -->

# sqb compile

> Compile models into resolved SQL, validate contracts, and write target artifacts - fully offline.

Online: https://sqlbuild.com/docs/cli/compile/

## Contents

- Usage
- Flags
- What compile does
- Contract diagnostics
- Output
- Column lineage modes
- Reusing an unchanged compile
- Compiling after an edit
- Forcing a fresh compile

`sqb compile` resolves references, expands macros, runs SQL analysis, checks column contracts,
computes column lineage, evaluates Rules, and writes compiled SQL to `target/compiled/`—fully
offline without connecting to the warehouse. Exits `1` on any error.

```bash
sqb compile
```

```text
Compile ready  12 models

└── fact_orders                        FAIL 13 columns

error[K001]: declared column 'customer_id' was not found in statically inferred output
  ...

✗ Project compiled  12 models, 1 seed, 2 functions, 1 error, 0 warnings
  Wrote: target/compiled/
```

Only failing models are listed by default; `--verbose` lists every model (`OK` or `FAIL`).

## Usage

```bash
sqb compile [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`.

## Flags

| Flag | Description |
| --- | --- |
| `SELECTOR ...`, `--select`, `-s`, `--select-file`, `--exclude` | Limit analysis and reporting to selected resources (discovery still validates whole-project refs; `--manifest` and `--dag` always cover the full project) |
| `--no-sql-analysis` | Disable SQL syntax, binding, type, and semantic checks |
| `--no-cache` | Bypass compile reuse, delta compile, and Rules cache ([Forcing a fresh compile](#forcing-a-fresh-compile)) |
| `--discover` | Run `@discover` functions live for this compile ([Discovered nodes](../concepts/python-nodes/discovered-nodes.md)) |
| `--allow-missing-secrets` | Run without provider secrets ([Secrets](../concepts/python-nodes/providers.md#secrets)) |
| `--defer-to <target>` | Resolve unselected references against another target |
| `--lineage-mode fast\|rich\|none` | Column lineage mode (default `fast`; see [Column lineage modes](#column-lineage-modes)) |
| `--manifest`, `--dag` | Write `target/manifest.json` (and `target/semantic.json` for a [semantic layer](../concepts/semantic-layer.md#compiled-output)) or `target/sqlbuild_dag.json` |
| `--json` | Emit full structured compile report as JSON |
| `--verbose`, `-v` | List every model, partial semantic checks, and slowest Rules ([Text output](#text-output)) |

## What compile does

1. **Discovery & graph:** Load project config, models, sources, seeds, functions, audits, tests,
   macros, and Python nodes; resolve references and expand macros.
2. **SQL analysis, lineage & contracts:** Validate SQL
   ([Semantic compilation](../concepts/semantic-compilation.md)), compute column lineage, and check
   declared columns/contracts (`K001`–`K006`, `K013`).
3. **Rules:** Run selected built-in Rules, then custom Rules (type-dependent Rules are skipped
   with a note when SQL analysis is off). Use [`sqb rules run`](rules.md) to test specific
   Rules without changing config.
4. **Write artifacts:** Write compiled SQL under `target/compiled/` (`sql/models/`,
   `sql/functions/`, `sql/audits/`, `tests/`), cleaning stale files.

### When compile finds errors

An error found once the graph is built, in SQL analysis, contracts or Rules, exits `1`, keeps the
last passing `target/compiled/` and `target/manifest.json`, and writes the compile's SQL to
`target/compiled-failed/` in the same layout. Each failing model's file starts with a header
listing its errors, and the summary lists those files under `Failed SQL:`. With `--manifest`, the
failing compile's manifest goes to `target/compiled-failed/manifest.json`, and the summary and
`--json` output name that path. The next passing compile removes `target/compiled-failed/`.

An error while loading the project or building the graph, such as an unknown macro, exits `1`
before anything is written. The last line reads `✗ Project compiled  nothing written`.

## Contract diagnostics

| Code | Meaning |
| --- | --- |
| `K001` | Declared column missing from query output |
| `K002` | Inferred column type does not match declared type |
| `K003` | Column type cannot be inferred (with `type_enforcement`) |
| `K004` | `nullable false` column can produce `NULL` |
| `K005` | `contract enforced` model outputs an undeclared column |
| `K006` | `contract enforced` model declares no columns |
| `K013` | String literal in an enum-typed enforced column is not a valid enum member |

Models without `contract` are checked unless `[settings] check_declared_columns = false`
([Contracts](../concepts/models/contracts.md)).

## Output

### Text output

Each phase prints its duration and counts (`✓` in TTY, `START`/`OK`/`FAIL` in non-TTY). With
`--verbose`, `Rules` also lists the slowest project Rules and stage timings, and partial semantic
checks list each affected model and reason.

### JSON output

`sqb compile --json` includes `summary`, `resources`, `diagnostics`, `compile_timings` (phase
durations, cache hit/miss counters, per-custom-Rule `custom_rules.<code>.*` timings, and
`total_ms`), `full_compile_reason`, `lineage_mode`, and `artifacts`.

`full_compile_reason` names why the compile ran in full, such as `no_previous_compile`,
`project_file_changed` or `no_cache`. It is `null` for a delta compile and for a reused compile.

## Column lineage modes

| Mode | Description |
| --- | --- |
| `fast` | Default; lightweight column extraction from model metadata |
| `rich` | Full SQL analysis with transform classification; slower on large projects |
| `none` | Skip column lineage |

Use [`sqb lineage`](lineage.md) to inspect full column graphs.

## Reusing an unchanged compile

When all project files, CLI flags, relevant environment variables (`SQLBUILD_*`, `SQB_*`,
referenced `${ENV:...}` / `@@ENV:...`, and provider env files), Python environment, and output
files match the previous compile, `sqb compile` replays the cached result (including failed
compiles) and prints `Inputs unchanged; reused the previous compile` to stderr.

Reuse requires deterministic macros, hooks, providers, and custom Rules
([Macros must be deterministic](../concepts/macros/python-macros.md#macros-must-be-deterministic));
compiles reading `run.id` are never reused.

## Compiling after an edit

When only model SQL or SQL test files changed since the previous compile, `sqb compile` runs a
**delta compile**, checking only the edited files and models affected by upstream schema changes
while reusing everything else (project-wide Rules still evaluate across the project). Output is
identical to a full compile, and stderr ends with
`Compiled 1 changed file(s) against the previous compile (1 model(s), 0.2s)`.

Every full compile prints its reason to stderr before it starts:

```text
Full compile: sqlbuild_project.toml changed
```

Structural edits run a full compile: added, deleted or renamed files; config, YAML or macro
changes; header changes beyond `description`/`columns`/`audits`/`contract`/`view` ↔ `table`; a
change to a model's `audits` or column audits in a project with jobs or sensors; and a compile that
passes after one that found errors. Edits that still leave errors stay delta compiles.

A full compile after an edit a delta compile should handle prints a warning naming the edited
files, so you can report it:

```text
Warning: full compile after editing sql/models/orders.sql: the delta compile failed: ...
```

Disable delta compiles with `[settings] delta_compile = false` or `SQLBUILD_DISABLE_DELTA_COMPILE=1`.

## Forcing a fresh compile

Because reuse checks file metadata (size and timestamps), edits on network filesystems, preserved
timestamps (`touch -r`, `rsync -t`), or unimported external package files may be missed:

| Goal | Setting |
| --- | --- |
| Full compile once (also bypasses Rules cache) | `sqb compile --no-cache` |
| Always compile in full | `SQLBUILD_DISABLE_COMPILE_REUSE=1`, `SQLBUILD_DISABLE_COMPILE_CACHE=1`, or target `compile_cache = false` |
| Disable delta compiles only | `[settings] delta_compile = false` or `SQLBUILD_DISABLE_DELTA_COMPILE=1` |

`--manifest`, `--debug`, and profiling flags also always compile in full.
