<!-- generated-by: sqlbuild skills -->

# sqb test

> Run SQL unit tests, multi-model tests and the project's Python tests in isolation.

Online: https://sqlbuild.com/docs/cli/test/

## Contents

- Usage
- Flags
- Output
- Local and warehouse runs
- Statement summary
- Python tests
- Run only affected tests
- Exit codes
- Examples

Runs SQL unit tests, independently reported parameterized cases, and multi-model tests without
building models, then the project's [Python tests](#python-tests) with pytest. Useful for
validating test logic independently.

## Usage

```bash
sqb test [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`, and both forms can be combined. `--project-dir <path>`, `--no-color`, and `--debug` can go before or after the command name.

## Flags

| Flag | Description |
|------|-------------|
| `--no-sql-analysis` | Disable compile-time SQL analysis (`--no-sql-validation` is an alias) |
| `SELECTOR ...` | Positional selectors, the same as `--select` |
| `--select`, `-s` | Select tests by name (`order_status_rules` or `test:order_status_rules`), or the tests targeting specific models |
| `--exclude` | Exclude tests by name, or the tests targeting specific models |
| `--server`, `--location-id`, `--ca-cert` | Read the runs that [`run:`, `failed:` and `skipped:`](../concepts/selectors.md#selecting-from-a-past-run) name from this server's runs of the location, with your [`sqb login`](login.md) session, instead of the local Recall history |
| `--warehouse <name>` | Snowflake warehouse for this invocation; overrides the target's `query` [warehouse group](../concepts/adapters/snowflake.md#command-group-warehouses) and the connection warehouse |
| `--test-timeout <duration>` | Time limit for each test in this run, such as `30s` or `2m`, or `disabled`; overrides `TEST(timeout ...)`, the target and `[settings] test_timeout` |
| `--run-on auto\|local\|warehouse` | Where unit tests run; overrides the target's and `[settings]` `test_run_on`. See [Local and warehouse runs](#local-and-warehouse-runs) |
| `--verbose` | Print every refusal that keeps a test off DuckDB in full, instead of the census |
| `--since <ref>` | Run only the tests affected by changes since the merge base of `<ref>` and `HEAD` (see [Run only affected tests](#run-only-affected-tests)); `@base` reads `[git] base_ref` |
| `--explain` | Print where each test runs and why; with `--since`, also why it was selected |
| `--sql` | Run only SQL tests |
| `--python` | Run only [Python tests](#python-tests); cannot be combined with `--inspect` or `--since` |

Test names are globally unique, so a bare test name selects exactly that test. `test:<name>` is the
explicit form and accepts the same glob patterns as names, such as `test:orders_*`. A bare pattern
selects tests only when it matches no other resource. Test selectors are unioned with model
selectors, so `sqb test test:order_status_rules stg_orders` runs that test and every test targeting
`stg_orders`. Test selectors cannot use `+` graph expansion or `,` intersection. Only `sqb test` and
`sqb build` accept test selectors; other commands reject them with `S013`.

Parameterized cases use parent-level selection. Selecting a test or a target model includes every
case of each matching `TEST` template, and `--case` narrows the run to one case name.

Text output identifies each case as `<parent> [<case>]` and includes its source path and safe typed
parameters. Structured JSON emits one check per case with stable source/block/case identity,
declared parameter types and nullability, typed values, and a content fingerprint. Exact decimals
are strings in JSON so their scale is preserved. Each test check in JSON output reports its
`duration_ms`.

On terminals at least 120 columns wide, each test row also shows how many real (unmocked) models
the test executes, such as `3 real models`. A test that runs past its [time limit](../concepts/testing-reference.md#time-limits) is reported as `TIMEOUT`,
counted under `TIMEOUT=` and excluded from `FAIL=` in the summary line
(`PASS=4  FAIL=0  TIMEOUT=1  TOTAL=5`), and the run continues with the remaining tests. In `--json`
output, `summary.fail_count` still includes timed-out tests, and `summary.timeout_count` reports how
many of them timed out. A timeout still fails the run: `sqb test` exits `1`.

## Output

`sqb test` prints a header, one row per test, then what went wrong, with the summary line last:

```
Tests ready  5 selected, 4 local, 1 on the warehouse
  note: 1 test runs on the warehouse: fn:HASH 1 (--explain for where)

Execution  sqb test  (concurrency: 4, DuckDB and snowflake)

✓ Test functions prepared  (0.05s)

  fct_orders  (2 tests)
  1/5  test      totals_match            PASS     local        0.12s
  2/5  test      refunds_net_out         FAIL     local        0.09s
         └── expected  fct_orders        FAIL     2 rows differ

  3/5  test      test_stg_orders         PASS     local        0.03s
  4/5  test      test_dim_customers      PASS     local        0.04s
  5/5  test      test_order_status       PASS     warehouse    0.84s

Failures:

  fct_orders__refunds_net_out  (test, local)
    error     expected rows of fct_orders differ: 1 missing, 1 extra (2 expected, 2 actual)
                 order_id  status
              -  1002      refunded  missing
              +  1002      shipped  extra
              status: expected refunded, actual shipped  changed
    test      tests/unit/fct_orders/refunds_net_out.sql

Failed (1):
  ✗ fct_orders__refunds_net_out  2 rows differ

  4 local, 1 on the warehouse
  Statements: 5 on the warehouse (CREATE 2, DROP 2, WITH 1); compile 0.4s, execution 0.1s
✗ Completed with errors  PASS=4  FAIL=1  TOTAL=5  (1.32s)
```

- The header counts the selected tests and where they run.
- The `Execution` line names the engines that run: `DuckDB`, or `DuckDB and <adapter>` when some
  tests also run on the warehouse.
- A model that more than one test targets heads its tests, and each row shows the test without
  the `<model>__` prefix. A long name is cut in the middle to fit the terminal.
- A passing test is one row. A failed test also lists its expectations (`expected <model>`,
  `assertion <name>`) and its error, cut to two lines. `--verbose` lists the expectations of
  passing tests too.
- In a terminal, a footer at the bottom shows the counts so far, how many tests are running, how
  many finished and wait to print, and the test running longest. Results print in the order the
  tests were selected. Without a terminal, a heartbeat line prints instead, as `sqb build` does.
- After the run, `Failures:` gives each failed test's full name and its whole error, the
  differing rows, the statement that failed with its compiled SQL under `target/run/tests/`, and
  the test file. A code frame is shown only when the warehouse names the line; DuckDB's own
  `LINE n:` frame is printed as DuckDB writes it.
- `Failed (N):` lists each failed test with a short reason, at most 20 without `--verbose`.
- The detail lines and the summary line come last.

## Local and warehouse runs

Each SQL test runs locally in DuckDB or on the warehouse, decided per test at compile time; see
[Running tests locally](../concepts/testing-reference.md#running-tests-locally). Each row names
where its test ran, and the detail line before the summary splits the total.

In `auto`, the header has a `note:` line that counts the tests going to the warehouse by cause.
`--explain` adds where each cause is written, one `[N] reason  place` row per place:

```
Tests ready  40 selected, 37 local, 3 on the warehouse
  note: 3 tests run on the warehouse: fn:HASH 2, project function 1 (--explain for where)

On the warehouse (3 tests)
  [ 2] fn:HASH           @py.status_hash  sql/models/staging/_sqlbuild/_macros/python/hashing.py:6
  [ 1] project function  customer_orders
```

A test that hits a SQLBabel guard or a DuckDB internal error while it runs locally runs again on
the warehouse in `auto`, and a `note:` line after the rows says how many moved and why.
`--verbose` prints the full diagnostics after the run, as notes (`note[SBL0008]`), since these
tests still ran.

With `--run-on local`, a test DuckDB can't run as the warehouse would is not run. The header
draws where each test runs and the causes:

```
Tests ready  40 selected, 37 local, 3 can't run locally

Run on (40)
├── local                    37   DuckDB
└── can't run locally         3   2 causes, listed after the run
    ├── fn:HASH               2   SBL0008 · 2 models
    └── project function      1
```

Those tests get no row and are counted under `NOT_RUN=`. When nothing failed, the summary line
lists the counts, such as `37 passed · 3 couldn't run locally · 0 failed`, and `sqb test` exits
`2`. A test that does not run for want of a warehouse connection (`T008`, in `auto`) is counted
under `NOT_RUN=` too, with a `Not run (N): needs the warehouse (no connection)` line.

After `Failures:`, `Can't run locally (N tests):` sums up the causes in about one screen, one row
per cause with its tests, models and places, grouped by who can act on it:

```
Can't run locally (40 tests):

Fix in your SQL (31 tests):
  SBL0003  SQLBabel can't convert DATEDIFF for these types    8 tests · 8 models · 8 places  [1]
  SBL0003  SQLBabel can't convert TO_VARCHAR for these types  6 tests · 6 models · 6 places  [2]
  +12 more causes · 17 tests
  [1] convert the value to a wall time first: `CONVERT_TIMEZONE('UTC', col)::TIMESTAMP_NTZ`
  [2] the label names the operand types this function covers; cast the operand to one of them

Allow a known difference (2 tests):
  SBL0008  HASH gives a different value in DuckDB                     2 tests · 2 models  [3]
  [3] allow it for local tests in sqlbuild_project.toml with `[testing.local] allow = { hash = true }`

Tool gaps (7 tests):
           SQLBabel guard: json_fidelity, float_text +1                              5 tests
  SBL0002  SQLBabel can't convert IS_DOUBLE yet                             2 tests · 1 model

  Every cause in full: target/test-refusals.txt or --verbose; every test: --json (refusals[].tests).
```

| Section | Causes |
| --- | --- |
| Fix in your SQL | A change to the project's SQL lets the test run locally; the help says which |
| Allow a known difference | A difference DuckDB has from Snowflake that `[testing.local] allow` can accept |
| Tool gaps | A construct SQLBabel or SQLBuild doesn't run locally yet |
| Internal errors | DuckDB failing on converted SQL, or a construct only SQLBuild's generated comparison holds; shown in full |

Each help prints once, as a numbered note that every row sharing it points to. A section lists
its six causes with the most tests and counts the rest.

Every run with refusals writes the full report to `target/test-refusals.txt`, and `--verbose`
prints it in place of the summary: one block per cause, with its notes and help, then each place
the construct is written. A macro gets one frame from the macro's own source and `= used by` with
the models it expands into; a construct written in a model, test or fixture gets a frame for that
file. A construct that only the comparison SQLBuild generates for the test holds is titled
`SQLBuild problem:` and points at the test's file. A note or help an earlier block already printed
reads `as for <that block> above`. A run without refusals removes the file.

With `--json`, each check has `run_on` (`local` or `warehouse`) and `run_on_reason` (the first
refusal's `<category>: <construct>`, or `null`), `summary` has `local_count` and
`warehouse_count`, and the document has `refusals`: each refusal once per construct and place,
with SQLBabel's `code`, `category`, `construct`, `reason`, `message`, `label`, `notes` and
`help`, its `path`, `line` and `column` (`line` and `column` are `null` when only the file is
known), `generated` (`true` when only SQLBuild's generated comparison holds the construct), its
`title` (`<category>: <construct>`), and `tests`, the tests it blocks.

## Statement summary

Before the summary line, `sqb test` and `sqb scenario test` print how many warehouse statements
the SQL tests or scenarios sent, by leading keyword, and how long the warehouse spent compiling and executing them.
Statements of tests and scenarios that ran locally are not counted:

```
Statements: 12 on the warehouse (SELECT 7, CREATE 2, DROP 2, ALTER 1); compile 1.5s, execution 0.3s
```

With `--json`, the document gains a `statements` section with `total`, `by_kind` and
`compile_time`.

| Adapter | Compile and execution time |
| --- | --- |
| Snowflake | Read from `INFORMATION_SCHEMA.QUERY_HISTORY` after the run; `compile_time` has `compile_ms`, `execution_ms`, `timed_statements` and `identified_statements` |
| Other adapters | Not reported; the line says `compile time not reported by <adapter>` and `compile_time` is `null` |

Details:

- On Snowflake, statements that query history does not return yet are left out of the times, and
  the line says how many were found, such as `(10 of 12 statements in query history)`.
- When the query-history read fails, the counts still print and the line says
  `compile time unavailable (...)`; the run's exit code does not change.
- Statements from [Python tests](#python-tests) are not counted.

## Python tests

Python tests are pytest modules named `test_*.py` under `tests/python/nodes/`, `tests/python/providers/` and
`tests/orchestration/`. Each sits in the folder that mirrors the code it tests, so the tests of
`python/nodes/orders/storefront_import/asset.py` live in `tests/python/nodes/orders/storefront_import/`, and
the tests of the sensor `orchestration/sensors/orders/restock.py` in
`tests/orchestration/sensors/orders/test_restock.py`.

| Command | SQL unit tests | Python tests |
|---------|----------------|--------------|
| `sqb test` | Yes | Yes, when any exist; needs pytest installed |
| `sqb test --sql` | Yes | No |
| `sqb test --python` | No | Yes |
| `sqb test --since <ref>` | The affected tests | No |
| `sqb build` | Yes | Never |

pytest runs from the project directory with the same Python as SQLBuild and with
`--import-mode=importlib`, so tests import project code as `python.nodes.orders...`, `providers...` or
`orchestration.sensors...`.
Its output appears after the SQL test summary, followed by `Python tests passed` or
`Python tests failed`. `sqb test` exits `1` when either kind fails.

With `--json`, pytest writes to stderr so stdout stays one JSON document. When Python tests ran, the
document has a `python_tests` object with `status` (`success` or `failed`), pytest's `exit_code`
and the test `files`, and the top-level `status` is `failed` when either kind failed.

Selecting a Python node, such as `sqb test storefront_import`, runs the Python tests in that node's
mirrored folder. Selecting only models or unit tests runs no Python tests. When Python tests exist
but pytest is not installed, `sqb test` fails before running anything; install it, or run
`sqb test --sql`.

[Ad-hoc runs](../concepts/orchestration/ui.md#run-ad-hoc-commands) on a server run SQL tests only, and reject
`--python`.

[Python Rules](../concepts/rules/python-rules.md#testing-python) check where Python tests sit and
how they are written.

## Run only affected tests

`--since <ref>` runs only the tests a change can affect, which keeps CI on branch pushes from
running the whole suite. SQLBuild compiles the project as it was at the merge base of `<ref>` and
`HEAD`, straight from git objects without a checkout, and compares it with the working tree,
uncommitted edits included. A test is selected when:

- its own file changed or is new, or
- any node it actually executes changed: the models in its chain, the seeds, sources and
  functions they read, and the macros, enums, constants and audits they and the test file use
  (every case of a parameterized test counts), or
- a model, source or seed it mocks changed its declared columns: names, types, nullability or
  contract, which shape the mock's columns, or
- a project-wide input changed: see [Project-wide inputs](#project-wide-inputs).

The resolution is the one `--inspect` shows, so a test that mocks a model, source, seed or macro
is not selected when only that relation's SQL, data or upstream changes, while a downstream test
that really runs it is.

A node changed when its definition fingerprint differs. The fingerprint covers the model SQL with
formatting and comments ignored, the resolved configuration (including what `[defaults]` and
`[path_defaults]` contribute), columns and contract, attached audits, the values of the project
variables the model reads with `@@name`, and every macro, enum, constant, audit, function and seed
the node uses, resolved through [scopes](../concepts/declaration-scopes.md). A change to the
`[settings]` that shape compiled models counts as a change to every model. Descriptions do not
count; `meta` does.

A macro counts as changed when the Python file that defines it changes, or any project module it
imports, such as a helper under `python/nodes/`; when that code reads `ctx.vars`, a change to any project
variable counts too. A [SQL macro](../concepts/macros/sql-macros.md) counts as changed when its
arguments, result type or body change, or a project variable it reads; formatting, comments and its
description do not count. A node that calls a SQL macro also uses every SQL macro that macro calls. An enum, constant or audit counts as changed when its declaration file
changes other than in formatting and comments. A seed counts as changed with its data or column
types, a source with its declaration or inline expression, and a function with its definition.
Loaders, assets and checks are compared by their Python modules and the project modules
they import; they appear in the change summary but no unit test runs them.

### Project-wide inputs

Some inputs reach every test, so a change to any of them selects every test:

- the `[settings]` that shape compiled models;
- the adapter, `[connection]` and `[connections]` (including connection settings and adapter
  extensions), `[targets]` and the target in use, and project-local adapter modules under
  `python/adapters/`. Their values are compared by digest and never printed;
- the Python environment as the project records it: the git-tracked `pyproject.toml`, `uv.lock`,
  `poetry.lock`, `pdm.lock`, `Pipfile.lock` and `requirements*.txt` in the project directory or at
  the repository root, compared with line endings normalised. Untracked and ignored copies do not
  count. Any edit to `pyproject.toml` counts, even one unrelated to dependencies.

Environment variables a project reads with `${ENV:NAME}` in configuration or `@@ENV:NAME` in SQL
are part of the cache key of the base compile and of the fingerprints of the SQL that reads them;
their values are never printed.

`--since` cannot see code outside the project: modules imported from outside the project
directory, installed package versions that the files above do not record, and environment
variables read directly from Python with `os.environ`. Run the full suite when those change.

Added nodes count as changed. A model renamed with `migrate_from` is compared with its old
definition, so a pure rename selects nothing, while a rename that also edits the model counts as a
change. Deleted nodes select nothing and are listed in the summary.

```bash
# Tests affected by this branch
sqb test --since origin/main

# Read the ref from [git] base_ref in sqlbuild_project.toml
sqb test --since @base

# Only affected tests that target stg_orders, and say why each runs
sqb test stg_orders --since origin/main --explain
```

Selectors still apply: `--select` and positional selectors intersect with the affected tests, and
`--exclude` removes tests. `--explain` prints the reasons for each selected test, and `--inspect`
adds them to the resolved plan as `selected:` lines:

```text
Comparing with origin/main (merge base 1a2b3c4d5e)
Compiling base revision 1a2b3c4d5e...
Compiled base revision 1a2b3c4d5e (2.31s)
Changed since origin/main: 1 model, 1 macro changed; deleted: model legacy_orders
Selected 2 of 9 tests
  orders_rollup
    executes stg_orders (model SQL changed)
  order_timestamps
    executes macro to_utc (changed)
```

The base compile is cached under `target/since/` per merge-base commit, target, `--vars`, local
configuration and referenced environment variables, and the newest few are kept. `sqb test --since`
and `sqb scenario test --since` in the same CI job compile the base once when they use the same
target and `--vars`; `sqb scenario test` uses the default target, so a `sqb test --target` run
compiles the base separately. When no test is affected, the command says so and exits
successfully.

With `--json`, the progress and selection lines go to stderr, and the JSON document on stdout gains a
`since` section: the ref and merge base, the `changed`, `renamed` and `deleted` nodes, the number
of candidate tests, and each selected test with its reasons:

```json
"since": {
  "ref": "origin/main",
  "merge_base": "1a2b3c4d5e...",
  "changed": [
    {"kind": "model", "name": "stg_orders", "added": false, "aspects": ["sql"], "renamed_from": null}
  ],
  "renamed": [],
  "deleted": [{"kind": "model", "name": "legacy_orders"}],
  "candidate_count": 9,
  "selected": [
    {"name": "orders_rollup", "reasons": ["executes stg_orders (model SQL changed)"]}
  ]
}
```

The base revision must compile. When it does not, `--since` fails with the compile error instead
of guessing; compare with a later ref whose project compiles, or run without `--since`. A
`--target` that the base revision does not define, such as one the branch adds, compiles the base
with its default target instead; the run says so, and because the target changed, every test is
selected.

Details:

- SQL comparisons ignore layout and comments. In dialects where `--` starts a comment only before
  whitespace, such as MySQL, an edit inside an expression like `1--1` can go unnoticed.
- A file stored in Git LFS through a pattern anchored to a path, such as `/data/*.csv`, always
  counts as changed, so extra tests may run. Unanchored patterns such as `*.csv filter=lfs` work as
  expected.

`<ref>` is any git ref or commit, such as the merge request's target branch from a CI variable.
`--since` always takes a value. A ref that does not exist, or a shallow clone that does not reach
the merge base, fails with an error that says what to fetch, such as `git fetch --unshallow` or a
larger clone depth; it never silently selects nothing.

## Exit codes

| Code | Meaning |
|------|---------|
| `0` | Every selected test ran and passed |
| `1` | A test failed or timed out, or the command could not run |
| `2` | No test failed, but some selected tests did not run where asked: they can't run locally (`T007`) or need the warehouse and there is no connection (`T008`) |

A failure takes precedence: a run with a failed test and a test that did not run exits `1`.

## Examples

```bash
# Run all tests
sqb test

# Run tests for a specific model
sqb test stg_orders

# Run one test by name
sqb test order_status_rules

# Run one case of a parameterized test
sqb test test:order_status_rules --case open_case

# Allow each test two minutes in this run
sqb test --test-timeout 2m
```
