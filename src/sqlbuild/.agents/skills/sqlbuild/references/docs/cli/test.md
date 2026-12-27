<!-- generated-by: sqlbuild skills -->

# sqb test

> Run SQL unit tests, multi-model tests and the project's Python tests in isolation.

Online: https://sqlbuild.com/docs/cli/test/

## Contents

- Usage
- Flags
- Output
- Local and warehouse runs
- Inspect the plan
- Statement summary
- Python tests
- Run only affected tests
- Exit codes
- Examples

Runs SQL unit tests, parameterized test cases, and multi-model tests without building models,
followed by the project's [Python tests](#python-tests) via pytest.

## Usage

```bash
sqb test [SELECTOR ...] [flags]
```

## Flags

| Flag | Description |
| --- | --- |
| `SELECTOR ...`, `--select`, `-s`, `--exclude` | Select tests by bare name, `test:<name>` (supports globs), or target model name (unioned; test selectors do not take `+` or `,`) |
| `--case <name>` | Run one case of a parameterized test |
| `--run-on auto\|local\|warehouse` | Override `test_run_on` ([Local and warehouse runs](#local-and-warehouse-runs)) |
| `--since <ref>` | Run only tests affected since `<ref>` (`@base` reads `[git] base_ref`; see [Run only affected tests](#run-only-affected-tests)) |
| `--explain` | Show where each test runs and why (and selection reasons with `--since`) |
| `--inspect` | Show each selected test's plan and where it would run, without connecting or running it ([Inspect the plan](#inspect-the-plan)) |
| `--sql`, `--python` | Run only SQL tests or only [Python tests](#python-tests) (`--python` is incompatible with `--inspect` and `--since`) |
| `--test-timeout <duration>` | Per-test timeout (`30s`, `2m`, or `disabled`) |
| `--no-sql-analysis` | Disable compile-time SQL analysis |
| `--verbose`, `--json` | Print full local-refusal details and passing expectations; emit structured JSON |
| `--server`, `--location-id`, `--ca-cert` | Resolve [`run:` / `failed:` / `skipped:`](../concepts/selectors.md#selecting-from-a-past-run) selectors against a server |
| `--no-inherit` | Select a past run's nodes without [starting from its settings](../concepts/selectors.md#starting-from-the-runs-settings) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `query_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |

Parameterized cases report as `<parent> [<case>]` in text and as separate checks in `--json`
(preserving decimal scale as strings and reporting `duration_ms`). Timed-out tests report
`TIMEOUT`, exit `1`, and allow remaining tests to finish.

## Output

```text
Tests ready  5 selected, 4 local, 1 on the warehouse
  note: 1 test runs on the warehouse: fn:HASH 1 (--explain for where)

Execution  sqb test  (concurrency: 4, DuckDB and snowflake)

  fct_orders  (2 tests)
  1/5  test      totals_match            PASS     local        0.12s
  2/5  test      refunds_net_out         FAIL     local        0.09s
         └── expected  fct_orders        FAIL     2 rows differ

Failures:

  fct_orders__refunds_net_out  (test, local)
    error     expected rows of fct_orders differ: 1 missing, 1 extra (2 expected, 2 actual)
    test      tests/unit/fct_orders/refunds_net_out.sql

Failed (1):
  ✗ fct_orders__refunds_net_out  2 rows differ

  4 local, 1 on the warehouse
  Statements: 5 on the warehouse (CREATE 2, DROP 2, WITH 1); compile 0.4s, execution 0.1s
✗ Completed with errors  PASS=4  FAIL=1  TOTAL=5  (1.32s)
```

Passing tests print one row (`--verbose` also prints expectations). Failed tests show row diffs,
compiled SQL path under `target/run/tests/`, and test file location.

## Local and warehouse runs

Each SQL test runs locally in DuckDB or on the warehouse ([Running tests locally](../concepts/testing-reference.md#running-tests-locally)):

- **`auto` (default):** Runs convertible tests locally and falls back to the warehouse for
  unsupported constructs and for tests whose conversion fails inside SQLBabel (also retrying on
  the warehouse if local execution hits a SQLBabel guard or DuckDB error). Use `--explain` to see
  exact source locations causing warehouse fallback.
- **`local`:** Never connects to the warehouse. Unconvertible tests are not run (`NOT_RUN=`),
  and exit `2` if no executed test failed. The summary and `target/test-refusals.txt` (printed in
  full with `--verbose`) open with `fixable in your project: N · needs SQLBabel or SQLBuild: M`:
  a test counts as fixable when every cause keeping it off DuckDB is a change to your SQL or an
  allowed known difference; every other test, DuckDB defects included, counts as needing the tools.
  The summary then groups causes by who can act (**Fix in your SQL**,
  **Allow a known difference**, **Tool gaps**, where a failure inside SQLBabel appears as
  `SQLBabel bug` with the message to report, **Internal errors** for constructs in the comparison
  SQLBuild generates, and **DuckDB defects** for internal errors DuckDB raises on converted SQL).
- **`--json`:** Adds `run_on`, `run_on_reason`, `summary.local_count`, `summary.warehouse_count`,
  and a deduplicated `refusals` list.

## Inspect the plan

`--inspect` compiles offline and shows what each selected test mocks, which real models it runs,
and where it would run and why. It never connects to the warehouse:

```bash
sqb test --select fct_orders --inspect --run-on local --json
```

- `--json` prints one JSON document on stdout instead of the text. `--json-output PATH` writes the
  document to `PATH` and still prints the text.
- With `--run-on local`, the JSON document reports every test as local, with what keeps it off
  DuckDB listed under `refusals`, and `warehouse_setup.needed` is `false`.
- The command exits `1` when the plan has errors, otherwise `0`.

| Field | Meaning |
| --- | --- |
| `command` | `test`, or `scenario test` for [`sqb scenario test --inspect`](scenario.md#flags) |
| `routing` | `local` when every test runs in DuckDB, `warehouse` when one needs the warehouse, `unresolved` when the plan has errors, `empty` when nothing is selected |
| `selected`, `errors` | Number of selected tests and of plan errors |
| `warehouse_setup` | `needed`, and the project `functions` the warehouse tests call |
| `cases` | Per test: `name`, `run_on`, `reason`, `refusals` (`code`, `category`, `construct`, `reason`, `help`), `functions` and `selected_because` |
| `warnings` | Each plan warning's `severity` and `message` |

## Statement summary

`sqb test` and `sqb scenario test` print warehouse statement counts by keyword and (on Snowflake,
from `INFORMATION_SCHEMA.QUERY_HISTORY`) compile vs execution time (`statements` object in
`--json`). Local DuckDB and Python test statements are excluded.

## Python tests

Pytest modules named `test_*.py` under `tests/python/nodes/`, `tests/python/providers/`, and
`tests/orchestration/` (mirroring the code they test) run automatically after SQL tests when
present (requiring `pytest` installed; pass `--sql` to skip them or `--python` to run only them).
Selecting a Python node runs tests in its mirrored folder; selecting only SQL models runs no
Python tests. `sqb build` and server ad-hoc runs execute SQL tests only.

With `--json`, pytest writes to stderr and adds a `python_tests` object to the JSON report. See
[Python Rules](../concepts/rules/python-rules.md#testing-python) for layout checks.

## Run only affected tests

`--since <ref>` compiles the merge base of `<ref>` and `HEAD` directly from Git objects and runs
only tests affected by changes in the working tree:

- The test file itself changed or is new.
- Any node the test actually executes (models, seeds, sources, functions, macros, enums, constants,
  audits) changed its definition fingerprint (ignoring SQL formatting/comments and descriptions).
- A mocked model, source, or seed changed its declared columns (names, types, nullability,
  contract)—mocked query/data changes do **not** trigger the test.
- Any [project-wide input](#project-wide-inputs) changed.

A pure `migrate_from` rename selects nothing; a rename that also edits the model selects affected
tests. `--select` / `--exclude` narrow the affected set; `--explain` prints why each test was
selected (`since` section in `--json`). The base compile is cached under `target/since/` and
shared with `sqb scenario test --since` when target and `--vars` match. Shallow clones missing the
merge base fail with fetch instructions rather than silently skipping tests.

### Files outside the project

The base compile extracts only the project directory. When discovery reads files beside it, such
as Python that loads `../config/<environment>/app.conf`, the base compile fails with `C484`. List
those paths, relative to the repository root, in `[git] since_include`:

```toml
[git]
since_include = ["config"]
```

`--since` then extracts them from the merge base in the same layout relative to the project, so the
base compile reads them as they were at that revision. A change to a tracked file under them,
committed or not, selects every test.

### Project-wide inputs

Changes to any of these select every test:

- `[settings]` keys that affect compiled models
- Adapter, `[connection]`/`[connections]`, `[targets]`, or project modules under `python/adapters/`
- Git-tracked Python manifests/lockfiles (`pyproject.toml`, `uv.lock`, `poetry.lock`, `pdm.lock`,
  `Pipfile.lock`, `requirements*.txt`)
- Git-tracked files under [`[git] since_include`](#files-outside-the-project) paths

External packages not tracked by those files and direct `os.environ` reads in Python are outside
`--since`; run the full suite when those change.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | All selected tests ran and passed |
| `1` | One or more tests failed or timed out, or the command errored |
| `2` | No failures, but some selected tests could not run (`T007` local refusal or `T008` missing connection) |

## Examples

```bash
sqb test                                       # all SQL and Python tests
sqb test stg_orders                            # tests targeting stg_orders
sqb test test:order_status_rules --case open   # one parameterized case
sqb test --since origin/main --explain         # only branch-affected tests
sqb test --test-timeout 2m                     # per-test timeout override
```
