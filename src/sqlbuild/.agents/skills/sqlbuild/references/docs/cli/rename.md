<!-- generated-by: sqlbuild skills -->

# sqb rename and sqb mv

> Rename or move a model, or rename a column, and update every reference in one verified step.

Online: https://sqlbuild.com/docs/cli/rename/

`sqb rename` and `sqb mv` update model names, file paths, or column names across the entire project
using compiler-bound facts rather than text search. All edits are verified by compiling a scratch
copy first—if anything cannot be rewritten safely or fails compilation, no files are modified.

## Usage

```bash
sqb rename <model> <new_name> [<model> <new_name> ...] [flags]
sqb rename --from-file <renames.tsv> [flags]
sqb mv <model> <path/to/new_file.sql | folder/> [<model> <destination> ...] [flags]
sqb mv --from-file <moves.tsv> [flags]
sqb rename <model>.<column> <new_name> [--cascade] [flags]
```

`model:` and `column:` prefixes are optional (`stg_orders` or `model:stg_orders`,
`stg_orders.amount` or `column:stg_orders.amount`). Sources, seeds, and functions are not renamed
by these commands.

## Flags

| Flag | Description |
| --- | --- |
| `--cascade` | For column renames, also rename downstream pass-through projections (`SELECT col`, same alias, `SELECT *`) |
| `--dry-run` | Print all edits and verify compilation without writing files |
| `--from-file <file>` | Read whitespace-separated `<model> <new_name>` or `<model> <destination>` pairs (ignores blank lines and `#` comments) |
| `--json` | Emit structured JSON (`operation`, `status`, `files`, `migrations`, `renamed_columns`, `manual`, `blocking`, `notes`, `rule_baseline`) |

## Rename or move

- **`sqb rename`** changes names in place (keeping the model file in its folder).
- **`sqb mv`** changes file location (taking a `.sql` path to move and optionally rename, or a
  folder ending in `/` to keep the model's name).

Both accept multiple pairs (or `--from-file`) validated together as one atomic change—batches
cannot target the same model twice, collide on destinations/names, or reuse a name relinquished in
the same batch (since the old name keeps a compatibility view). Column renames run one per command.

## What changes

**Model rename / move rewrites:**
- `__ref("<name>")` across models, tests, scenarios, audits, hooks, SQL functions, headers,
  schemas, and source/seed YAML; `__ref__<name>` / `__expected__<name>` CTEs; `cursor_inputs` and
  `relationships` audits; and job/job-group `select`/`exclude` selectors
  ([Jobs](../concepts/orchestration/jobs.md#rename-models-in-jobs)).
- **Single-model unit tests:** Renames `test_<name>*.sql` and `TEST(name ...)`, and moves mirrored
  `tests/unit/<folders>/` files alongside the model (keeping them in place with a note if moving
  would break a test-scoped declaration).
- **Scoped declarations:** Relocates macros, enums, constants, schemas, generic audits, and named
  hooks when [placement](../concepts/declaration-scopes/placement.md) changes, updating Python
  imports of moved macro modules and removing emptied folders.
- **Warehouse history:** Adds `migrate_from <old_name>` on table/view/incremental/snapshot models
  whose relation changes so the next `sqb build` migrates in place and leaves a compatibility view
  ([Model migrations](../concepts/models/migrations.md)).

**Column rename rewrites:**
- The producing projection, all bound downstream references, `MODEL(columns (...))`, column-valued
  config (`unique_key`, `cursor`, `cursor_inputs`, `relationships`, layout blocks), SQL-spliced
  audit expression arguments, and `__ref__`/`__expected__` fixture CTEs.
- Keeps downstream output names unchanged (`SELECT o.revenue AS amount`) unless `--cascade` is
  passed.
- Adds `<new> (migrate_from <old>)` on incremental/snapshot models for in-place
  [column migrations](../concepts/models/column-migrations.md).

## Pre-existing rule failures and refusals

- **Existing rule failures:** Projects with pre-existing Rule findings can still be refactored as
  long as no new or worsened failures are introduced (syntax, binding, or reference errors still
  block refactoring).
- **Refusals (exit `1`, no files written):** Colliding names/paths; pending `migrate_from` not yet
  cleared; macro-generated references or column reads; ambiguous `SELECT *` / `USING` / `NATURAL`
  joins; Python code referencing the renamed model/column or dynamic Python imports
  (`import <mod>` without `as`, `import *`, `importlib.import_module`); or layer-folder Rule
  mismatches (which print the equivalent one-step `sqb mv` command).
- **Not rewritten:** Descriptions and comments.

## Output and exit codes

```text
Rename model  stg_orders -> stg_order_lines
├── sql/models/marts/fact_orders.sql
│   └── 24:13   reference __ref("stg_orders")  ->  __ref("stg_order_lines")
├── sql/models/staging/stg_order_lines.sql  (moved from sql/models/staging/stg_orders.sql)
│   └── 1:8     migration + migrate_from stg_orders
└── tests/unit/test_fact_orders.sql
    └── 4:1     fixture   __ref__stg_orders  ->  __ref__stg_order_lines
Compiled: ok, 3 files changed
```

Exits `0` when applied or on a compiling `--dry-run`; exits `1` on refusal, compile failure, or
invalid arguments (with no files changed).
