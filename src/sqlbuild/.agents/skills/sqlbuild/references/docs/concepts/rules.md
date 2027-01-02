<!-- generated-by: sqlbuild skills -->

# Rules

> Turn repeated SQL and project review decisions into compiler-enforced requirements.

Online: https://sqlbuild.com/docs/concepts/rules/

## Contents

- What Rules are for
- How Rules work
- SQL Rules
- Built-in and custom Rules
- Dialect support
- When Rules run
- Rules compared with tests, audits, and contracts
- Findings and intentional exceptions
- Performance
- Continue

Code review is an expensive place to keep enforcing a decision the team has already made.

Comments such as these are useful once, but repetitive after that:

- “This query needs deterministic ordering before `LIMIT`."
- “Move this model into the agreed area and layer."
- “Final models cannot depend on another area's private intermediate models."
- “This incremental output needs a declared grain, an enforced contract, and a focused test."
- “External sources must enter through staging."

Rules turn those decisions into configurable compile-time requirements. They run over the same
project representation SQLBuild uses to produce executable artifacts, so a failed Rule is a failed
compile rather than an optional report somebody must remember to run.

## What Rules are for

Start with built-in Rules, then add custom Rules for requirements specific to your project.

- **Built-in Rules** are opinionated, reusable checks for areas such as SQL safety, contracts, and
  dependency boundaries. Select or ignore each Rule individually.
- **Custom Rules** encode local decisions such as directory structure, architectural boundaries,
  public interfaces, or the contract and test coverage required for a particular kind of model.

Both evaluate authored SQL and the compiled project without querying warehouse data. They use
compiler-owned facts about SQL, models, paths, configuration, columns, contracts, tests, audits,
declarations, and dependencies.

That context can be combined in one check—for example, allowing `SELECT *` in staging while requiring
contracted outputs in final models, or allowing cross-area dependencies only through an `interface`
model.

## How Rules work

Use `sqb rules show` to understand a Rule before enabling it:

```bash
sqb rules show SQLCLEAN004
```

```text
SQLCLEAN004: sqlclean004
Family: SQLCLEAN
Selected by its family: yes
Kind: built-in

Row selection is nondeterministic

Remediation: Add ORDER BY with a deterministic tie-breaker before LIMIT or OFFSET.
```

No configurable Rule runs until you select it. Without `select`, `sqb compile` runs only the
mandatory compiler checks. `Selected by its family` says whether a family code such as `SQLCLEAN`
includes the Rule; a Rule that says `no` runs only when you name its exact code.

Select Rules in `sqlbuild_project.toml`. This example enables the complete built-in SQL family:

```toml
[rules]
select = ["SQLCLEAN"]
```

An exact code such as `SQLCLEAN004` selects one Rule. A family code such as `SQLCLEAN` selects every
Rule in that family except the few that run only by exact code. To turn off only the SQL Rules, add
`SQLCLEAN` to `ignore`. Mandatory compiler correctness always applies.

Now consider a model that returns an arbitrary row because its `LIMIT` has no ordering:

```sql
-- sql/models/orders.sql
SELECT order_id FROM orders LIMIT 1
```

Run normal compilation:

```bash
sqb compile
```

The selected Rule reports the source location, problem, and remediation:

```text
error[SQLCLEAN004]: Row selection is nondeterministic
  --> sql/models/orders.sql:2:36
    |
  2 | SELECT order_id FROM orders LIMIT 1
    |                                    ^
  = help: Add ORDER BY with a deterministic tie-breaker before LIMIT or OFFSET.
```

Compilation fails before SQLBuild completes artifacts or opens a warehouse connection. Add
deterministic ordering and compile again:

```sql
SELECT order_id FROM orders ORDER BY order_id LIMIT 1
```

Use focused commands when discovering or adopting Rules:

```bash
sqb rules list
sqb rules run SQLCLEAN004
```

A focused run checks only the requested Rule or family. Run `sqb compile` before treating the whole
project as valid.

## SQL Rules

SQL linting is part of the Rules system rather than a separate command. The SQL Rules come from
[SQLClean](https://sqlclean.io), the SQL linter and formatter SQLBuild runs on every SQL body.
They have the same codes, findings and fixes as in the `sqlclean` command; see the
[SQLClean Rule reference](https://sqlclean.io/docs/rules/overview/).

The `SQLCLEAN` family covers deterministic SQL diagnostics such as:

- unsafe `NULL` comparisons;
- implicit cartesian joins;
- unordered `LIMIT` and `OFFSET`;
- unused CTEs;
- duplicate aliases;
- unstable window ordering;
- risky set-operation shapes;
- selected SQL structure and convention requirements.

`SQLCLEAN039` reports a query written as a relation in `FROM` or `JOIN`, such as
`FROM (SELECT ...) AS a`. It does not report a query inside an expression, such as
`EXISTS (SELECT ...)`, `IN (SELECT ...)` or a scalar subquery, or a `LATERAL` query.

These checks run through ordinary compilation. There is intentionally no separate `sqb lint`
lifecycle. If an SQL requirement affects whether the project is acceptable, the compiler enforces
it with the rest of the configured Rules.

Not every traditional lint concern should become a diagnostic. SQLBuild separates three kinds of
SQL responsibility:

| Responsibility | Owner | Example |
|---|---|---|
| Correctness required to understand the project | Compiler | Invalid syntax, unresolved references, incompatible output shape |
| Configurable, deterministic requirements | `SQLCLEAN` Rules (executed by the compiler) | Unordered `LIMIT`, unused CTE, implicit cartesian join |
| Canonical presentation | [`sqb format`](../cli/format.md) (separate from the compiler) | Capitalization, indentation, spacing, comma and clause layout |

Rules never rewrite source. `sqb format` rewrites source and does not decide whether a project
passes its configured Rules. This keeps diagnostics and source mutation separate.

## Built-in and custom Rules

SQLBuild maintains native built-in Rules for reusable requirements. SQL Rule codes begin with
`SQLCLEAN`, for example `SQLCLEAN004`. Rules that read the project, such as `SQBRGRAPH101`, begin
with `SQBR`. The `SQBRPYTHON` Rules check the project's Python: annotations, imports, function
shape and the layout of `python/nodes/`. They run only when `select` names `SQBRPYTHON` or one of its
codes; see [Python Rules](rules/python-rules.md). `SQBRORCHESTRATION101` keeps job and
sensor selections from listing nodes one by one; see
[Orchestration Rules](rules/orchestration-rules.md). The `SQBRPERFORMANCE` Rules find
Snowflake JSON payloads that repeat on every row; they run only when `select` names their codes. See
[Performance Rules](rules/performance-rules.md). `SQBRDECLARATION101` to
`SQBRDECLARATION104` require enums and constants instead of bare strings, numbers and dates in
comparisons; see [Named-decision Rules](rules/named-decision-rules.md).

Projects can define custom Python Rules under `rules/**/*.py`. Their codes begin with `XSQBR`, for
example `XSQBRARCH001`. Custom Rules use the same selection, findings, exceptions, execution order,
and cache system as built-ins.

```toml
[rules]
select = [
  "SQLCLEAN",
  "SQBRGRAPH",
  "XSQBRARCH",
]
```

  Write custom checks with `@rule`, `RuleContext`, and `Finding`.

## Dialect support

SQL Rules, and the built-in Rules that read SQL, such as `SQBRMODEL102` and the SQL-test Rules
`SQBRTEST201` to `SQBRTEST203`, run only where SQLBuild parses the project's dialect. Built-in Rules
that read SQL support these adapters:

| Adapter | Built-in Rules that read SQL |
|---|---|
| DuckDB, MotherDuck | Supported |
| PostgreSQL | Supported |
| Snowflake | Supported |
| SQLite | Supported |
| BigQuery, ClickHouse, Databricks, SQL Server | Not yet |

Where SQLBuild does not parse the dialect yet, `sqb compile` and `sqb rules run` show `L007`
warnings that name it: one per file for SQL Rules, and one per model or SQL test listing the
built-in Rules that did not run. `L007` never changes an exit code, including for `sqb plan` and
`sqb build`: it reports a gap in SQLBuild's dialect support, not a problem in your SQL.

Whether or not a Rule is selected, `sqb compile` fails with `P001` on SQL the parser reports as
invalid. The error gives the file, line and column and the token the parser stopped at, such as
``(sql/models/orders.sql:5:7): the duckdb parser stops at `AND` ``. Valid SQL the parser doesn't
read yet, such as `WITH TOTALS` without `GROUP BY` on ClickHouse, compiles with warning `P026`. On
Snowflake, SQLBuild can't yet tell the two apart, so both compile with `P026` and an error shows
when the warehouse runs the SQL.

## When Rules run

Rules run in every `sqb compile`, `sqb plan` and `sqb build`, after SQLBuild's own checks pass. If a
Rule fails, nothing runs in the warehouse. See
[Execution and caching](rules/execution-and-caching.md).

A code location, including the one `sqb dev` starts, runs the Rules when it loads the project, as
part of its compile. A finding fails the load, so the snapshot is not published and runs keep using
the last good one. Scheduled runs and plan previews on a published snapshot don't run the Rules
again. See [Check a location's health](../cli/location.md#check-a-locations-health).

## Rules compared with tests, audits, and contracts

Rules do not replace every form of validation:

| Capability | Question it answers |
|---|---|
| Mandatory compiler correctness | Can SQLBuild construct a trustworthy project and executable representation? |
| Rules | Does the authored and compiled project satisfy selected static requirements? |
| Contracts | Does a model declare and preserve the required output shape? |
| SQL tests | Does SQL logic produce an expected result for controlled inputs? |
| Audits | Does warehouse data satisfy a runtime quality requirement? |
| Runtime checks | Are external resources and execution state valid now? |

Use a Rule when the answer can be determined from source and compiler facts. Use a test when you
need to execute SQL against controlled data. Use an audit when the answer depends on warehouse data.

## Findings and intentional exceptions

A finding contains a stable code, project-relative path, line, column, explanation, and remediation.
This makes the same requirement usable in a terminal, JSON output, CI annotation, or agent workflow.

Intentional departures remain explicit and live only in the project's rules settings, in
`sqlbuild_project.toml` or its [configuration folder](project-config-folder.md). Exact and
relation-level exceptions and path- or resource-scoped ignores require a reason; exceptions are
stale-checked so obsolete entries do not silently accumulate. There are no inline suppression
comments, and mandatory compiler correctness cannot be excepted at all.

See [Findings and exceptions](rules/findings-and-exceptions.md) for configuration examples.

## Performance

Rules are cached per model, so editing one model re-checks only what it affects. The default SQL
Rules add about 14% to a cold compile and nothing to a warm one. See
[Benchmarks](../benchmarks.md#compiler-guards-in-ci) and
[Execution and caching](rules/execution-and-caching.md).

## Continue

    Select Rules or families and set options.
    Diagnostics, inline exceptions, and ignores.
    Annotations, imports, and `python/nodes/` layout.
    Keep published layers free of consumer variants.
    Catch expensive JSON fan-out on Snowflake.
    Name the values comparisons decide on.
    Evaluation order and dependency-aware caching.
    List, inspect, and run configured Rules.
