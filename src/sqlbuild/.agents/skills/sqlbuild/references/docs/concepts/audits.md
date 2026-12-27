<!-- generated-by: sqlbuild skills -->

# Audits

> Violation and measurement checks that gate data and record quality outcomes.

Online: https://sqlbuild.com/docs/concepts/audits/

## Contents

- Built-in generic audits
- Custom generic audits
- Measurement audits
- Audits that read other resources
- Singular audits
- Source and seed audits
- Severity and run scope
- Skipping SQL analysis and running standalone

Audits are SQL queries that verify data quality. **Violation audits** pass when they return zero
rows; **measurement audits** return one metric (and optional sample count) evaluated against
thresholds (`pass`, `warn`, `fail`, or `insufficient`).

For `error`-severity audits:
- **Table builds and seeds:** Run against the staging table before promotion; any failure
  preserves staging and leaves production untouched.
- **Incremental models:** Delta-phase audits validate each batch before DML is applied.

`warn`-severity failures are reported without blocking the build.

## Built-in generic audits

Available everywhere without defining files under `sql/audits/generic/`:

| Audit | Checks | Column-level parameters | Model-level parameters |
| --- | --- | --- | --- |
| `not_null` | Column has no `NULL` values | none | Not available |
| `unique` | Rows with no `NULL` key column are unique | none | `columns` (list) |
| `accepted_values` | Non-`NULL` values belong to `values` | `values` (list) | Not available |
| `relationships` | Rows with no `NULL` key column match a target row | `to` (`__ref`/`__source`/`__seed`), `field` | `columns` (list), `to`, `fields` (list) |

```sql
MODEL (
  description "One row per order",
  materialized view,
  columns (
    order_id (audits [not_null, unique]),
    customer_id (audits [not_null]),
    status (audits [accepted_values (values ["placed", "preparing", "completed", "cancelled"])]),
    payment_method (audits [relationships (to __ref("stg_payments"), field "method")]),
  ),
);
```

At model level, `unique` and `relationships` check several columns together. `relationships`
matches each of `columns` to the field in the same position of `fields`:

```sql
MODEL (
  materialized table,
  audits [
    unique (columns [region, order_id]),
    relationships (columns [region, customer_id], to __ref("customers"), fields [region, customer_id]),
  ],
);
```

Each one is named after its columns, and `relationships` also after its target, so several on one
model stay apart in build output and in `target/compiled/`. The example above runs
`unique__region__order_id` and `relationships__region__customer_id__customers`. Set `name` to
choose another. [Declared keys](models/keys.md) add these audits for you.

The built-in names are reserved. A project generic audit named `not_null`, `unique`,
`accepted_values` or `relationships` fails compilation with `P003`, naming the file to rename.

## Custom generic audits

Reusable SQL templates live in `sql/audits/generic/` (project-wide), `<folder>/_sqlbuild/audits/generic/`
(folder and below), or `<folder>/_sqlbuild/_audits/generic/` (folder only), following
[tightest-owner placement](declaration-scopes/placement.md) (`S024` / `S006`).

```sql
-- sql/audits/generic/expression_is_true.sql
AUDIT ();

SELECT *
FROM @relation
WHERE NOT (@expression)
```

| Placeholder | Value |
| --- | --- |
| `@relation`, `@column` | Attached relation (auto) and column name (column-level audits) |
| `@model`, `@source`, `@seed` | Attached resource name (only for its own kind; prefer `@relation` when shared) |
| `@name` / `@'name'` | Raw SQL / escaped SQL-literal argument passed at attachment |

Every passed argument must be used in the audit's SQL or evidence SQL (unused/misspelled arguments
fail compilation). Audit SQL resolves macros, enums, and constants from the audit's own owner
folder ([How Visibility Works](declaration-scopes/visibility.md)).

## Measurement audits

Separate the aggregate metric from optional bounded evidence:

```sql
-- sql/audits/generic/valid_order_rate.sql
AUDIT (
  evaluation measurement,
  value valid_rate,
  sample_count total_rows,
  sample_unit rows
);

MEASURE (
  SELECT
    COUNT(*) AS total_rows,
    100.0 * AVG(CASE WHEN @condition THEN 1 ELSE 0 END) AS valid_rate
  FROM @relation
);

EVIDENCE (
  SELECT * FROM @relation WHERE NOT (@condition)
);
```

```sql
MODEL (
  description "Valid order rate",
  audits [
    valid_order_rate (
      condition "order_id IS NOT NULL",
      minimum_samples 100,
      evidence_limit 20,
      thresholds (warn (below 99.9), error (below 99)),
      meta (region "emea"),
    )
  ]
);
```

`minimum_samples` keeps low-volume measurements distinct as `insufficient`. `meta` attaches
JSON-compatible metadata stored in `_sqlbuild_audit_results.audit_meta_json`, lifecycle events, and
JSON output without affecting SQL evaluation.

### Evidence

On warn/fail, violation audits keep failing rows and measurement audits run `EVIDENCE` (default
`evidence_limit 20`, capped at 64 KB). Evidence is recorded in `_sqlbuild_audit_results.evidence_json`,
`audit_completed` events, and [Recall](observability/recall.md#audit-evidence)
(controlled by `audit_evidence`).

### Audit factories and result history

<a id="result-history"></a>

- **Audit factories:** Generate cases from Python with `@audit_factory` returning `AuditCase(...)`
  lists and attach via `MODEL (audit_factories [order_quality])`.
- **Result history:** Outcomes append to `_sqlbuild_audit_results` in the schema of
  [SQLBuild's own tables](project-configuration.md#sqlbuilds-own-tables-without-a-target-schema) and emit `audit_completed`
  events as each audit finishes; state write failures never change audit outcomes or exit codes.

## Audits that read other resources

An attached audit can query other models, sources, seeds, or table functions (such as a lookup
seed via `__seed("order_statuses")`). It waits for any selected read resources, including ones
it reads through unselected models, gates its target like any other audit, and blocks the target
if an upstream read fails. Reading a resource
downstream of its own target fails compilation (`P005`—use a singular audit instead). In partial
builds, unselected reads use existing tables (failing `S301` if missing; see
[Missing upstream dependencies](../cli/plan.md#missing-upstream-dependencies)).

## Singular audits

Standalone cross-resource SQL files under `sql/audits/singular/` or
`<folder>/_sqlbuild/audits/singular/` (must reference 2+ models, or a model plus a source, seed,
or table function—single-model or source-only files fail with `P004`):

```sql
-- sql/models/marts/_sqlbuild/audits/singular/orders_have_payments.sql
AUDIT (name "completed_orders_have_payments", severity error);

SELECT o.order_id
FROM __ref("fact_orders") o
LEFT JOIN __ref("stg_payments") p ON o.order_id = p.order_id
WHERE p.payment_id IS NULL AND o.order_status = 'completed'
```

If one referenced model is downstream of all others in the build, the audit gates that model.
Otherwise it runs as soon as every relation it references that the build rebuilds is done; a
relation the build doesn't rebuild is read as it stands in the target.

A failing `error` audit of this kind holds back only the models built from **all** the relations it
references, and the build fails. For an audit over `orders` and `customers`, a model that joins
the two is skipped, while models built from only one of them still publish. A `warn` audit holds
nothing back. `sqb plan` lists each such audit under `Audit gates` with the models it gates,
and `sqb plan --json` reports them under `audit_gates`. An audit that gates nothing runs at the end
of the build.

When an implicitly selected singular audit references a relation missing from the target, it is
skipped as `NOT RUN` without failing the build; selecting it explicitly (`audit:...`) fails
planning with `S301`.

## Source and seed audits

Attach table- and column-level audits in source and seed YAML:

```yaml
sources:
  - name: raw__orders
    description: Orders
    columns:
      - name: id
        audits: [not_null, unique]
    audits:
      - expression_is_true:
          name: no_future_orders
          expression: "ordered_at <= CURRENT_TIMESTAMP"
```

- **Source audits** run before dependent models build; `error` failures block downstream models.
  Unreferenced sources are audited only when selected by name or when loading is disabled.
### Seed audits

Seed audits use the same YAML syntax (`seeds:` instead of `sources:`). During `sqb build` a seed
loads into a staging table and is audited there before it replaces its table, as a table model is,
so an `error` failure keeps the previous rows and blocks downstream models. With
`table_promotion_mode = "immediate"`, the seed loads into its table and is audited afterwards.
`sqb seed` loads seeds without auditing them.

## Severity and run scope

Set `severity` and `run_scope` where a model, source or seed uses a generic audit, as in
`audits [not_null (severity warn)]`, or for every audit with `default_audit_severity` and
`default_audit_run_scope` under `[settings]`. A singular audit sets them in its own `AUDIT` header,
and a measurement audit's severity comes from its thresholds. A generic audit's own header can't set
them: compilation fails with `P001`, naming the file.

- **Severity:** `error` (default, set via `[settings] default_audit_severity`) blocks promotion/DML;
  `warn` reports and continues. Warehouse query errors fail regardless of severity.

### Run scope

`delta_and_final` (default; degrades to `final` on non-incremental models) audits each incremental
delta (`audit (d)`) before DML and the target (`audit (f)`) afterward. `final` audits once before
promotion.

### Ignoring audit failures

Pass `--ignore-audit-failures` to `sqb build`—or configure `ignore_audit_failures = true` under
`[settings]`, `[targets.<name>]`, or a job `[settings]`—to run and record every audit while still
promoting tables, applying DML, and building downstream (incompatible with `--no-audits`, `C419`).
Precedence: CLI flag (`--ignore-audit-failures` / `--no-ignore-audit-failures`) -> job -> target
-> `[settings]` (default `false`). Ignored failures record outcome `error` with `ignored: true`
and exit `0` unless something else fails.

## Skipping SQL analysis and running standalone

- Add `sql_analysis false` to an `AUDIT(...)` header when the parser cannot read vendor-specific
  SQL (subject to `[settings] require_sql_analysis`; see
  [Requiring SQL analysis](models/configuration.md#requiring-sql-analysis)).
- Run audits without building models via [`sqb audit`](../cli/audit.md) (supports `--concurrency`).
