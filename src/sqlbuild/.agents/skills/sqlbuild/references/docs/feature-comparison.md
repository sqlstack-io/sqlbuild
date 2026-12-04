<!-- generated-by: sqlbuild skills -->

# Feature Comparison

> Feature comparison between SQLBuild, dbt, and SQLMesh.

Online: https://sqlbuild.com/docs/feature-comparison/

## Contents

- Feature comparison
- Where each tool fits

SQLBuild, dbt, and SQLMesh are all SQL pipeline frameworks. They share common ground but differ in design philosophy and feature focus. The dbt column covers dbt v2 unless it names dbt v1; the SQLMesh column covers SQLMesh 0.236.

## Feature comparison

### Testing

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Multi-model tests | Chain across multiple models | Single model; every direct parent mocked | Single model (plus its CTEs); every direct parent mocked |
| Typed parameterized unit tests | Independent named cases with adapter-rendered scalar values | No | No |
| Macros as test helpers | Tests are SQL - macros work as reusable fixture generators | No (static dict, CSV or SQL fixtures) | No (static YAML, CSV or SQL fixtures) |
| E2E scenario tests | Fixture worlds with real graph execution | No | No |
| Local E2E replay | Capture from warehouse, replay in DuckDB | Single-model local unit tests, experimental | Single-model tests in DuckDB; `create_test` captures one model's inputs |
| Macro / UDF / table function tests | `TEST(mode macro)`, `TEST(mode udf)`, or `TEST(mode table_fn)` | Only through a model that calls them | No |
| Zero-row assertions | `__assert__` CTEs in tests and scenarios | Data tests and checks on built tables, not in unit tests | Audits on built tables, not in unit tests |
| Failure diagnostics | Bounded, redacted unexpected and missing row samples in text and JSON | Unit tests: cell diff; data tests: failing-row count, optional failures table | Missing and unexpected rows, and cell diffs |
| Change-aware tests | `--since <ref>` runs only the unit tests and scenarios a change affects, with the reason for each | `state:modified` selection against a saved manifest | `plan --test-changed-only` runs tests for models in the plan |

### Audits

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Built-in audits | not_null, unique, accepted_values, relationships | not_null, unique, accepted_values, relationships | Extensive (statistical, string pattern, etc.) |
| Blocking audits | Block promotion from staging table | Tests run after materialization | Audits gate plan application; run-time audits execute after the interval is materialized |
| Delta/interval-scoped audits | Per-microbatch audit cycle before DML | No | Audit query filtered to processed intervals for time-range models |
| Measurement audits | Thresholds, minimum samples, bounded evidence, and immutable result history | Package/custom test patterns | Custom audits |
| Audit factories | Typed Python factories generate equivalent reviewed audit instances | Macros/packages | Python audit definitions |

### Compilation

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| SQL analysis | Offline syntax, binding, type inference, semantic checks, and lineage | dbt v1: none; dbt v2: compile-time (not in `dbt-oss`) | Compile-time |
| Focused compilation | Full graph integrity; deep analysis on selection and required upstream | Selected compilation | Selected planning |
| Column-level lineage | Compile-time, fast and rich modes | dbt v2 with strict static analysis, or dbt Catalog (Enterprise) | Compile-time |
| Column contracts | Compile-time inference plus runtime enforcement (`contract enforced`) | Runtime YAML schema contracts | Schema contracts via plan |
| Existing-schema contracts | Online read-only diff and repository generation | Codegen packages | External tooling |
| Rules and formatting | Built-in and custom compile-time rules, reasoned suppressions, and formatting | Packages and external tools | Built-in formatter, and a linter with custom Python rules (`sqlmesh lint`) |
| SQL transpilation | For local E2E replay into DuckDB | No | For cross-dialect model execution |
| Python macros | `@py.name()` syntax | No (Jinja only) | SQLMesh macro syntax |
| SQL macros | Typed `@sql.name()` macros, each call checked against the caller's column types at compile time | Jinja macros | Typed Python macros (type hints check and convert arguments) |
| Compiler-enforced declaration scopes | Project, descendant-public, exact-owner-private, and model-private tiers with offline `sqb scope` inspection | No lexical declaration scopes | No lexical declaration scopes |
| Jinja support | No (Python macros instead) | Yes (core templating) | Yes |

### Incremental

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Incremental strategies | append, delete_insert, merge, SCD Type 2 | append, delete_insert, merge, snapshots | delete_insert (time-range), merge (unique-key), SCD Type 2, partition |
| Microbatch execution | Watermark and rolling-window strategies, per-batch audits, limits, and opt-in concurrency | Microbatch | Batch size support |
| Interval progress | Sequential runs derive progress from target/input cursors; concurrent runs coordinate with append-only facts | No | Tracks intervals in a state store |
| SCD Type 2 models | Timestamp and check strategies, historical input, hard deletes | Snapshots (timestamp and check strategies) | `SCD_TYPE_2` model kind (timestamp and check strategies) |

### Planning and change detection

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Warehouse-native state | Append-only tables in the warehouse; no external state database | manifest.json artifacts | Requires external state store (SQLite/PostgreSQL) |
| Source freshness | `sqb freshness` with adapter/column/sql strategies, lag tolerance, and CI gating | `dbt source freshness` | No dedicated freshness command; `signals` gate model evaluation until external data is ready |
| Replay on upstream change | Each model replays only for its own change, per its own `replay_on_change`; upstream changes never replay downstream history | No cascade control | Cascades through version hashes |

### Environments

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Data diffs | Full row-level data comparison across targets | Enterprise CI, or one model at a time in the VS Code extension | Table diff |
| Zero-copy cloning | `sqb clone` | No | No |
| Safe refactoring | `sqb rename` and `sqb mv` rewrite references and Python imports, verify the result compiles, and keep old-name views | VS Code extension (dbt v2) updates `ref()` calls on rename | No |
| Stale object cleanup | `sqb janitor` archives relations no longer in the project, shows which are still in use, and deletes archives after retention | No | `janitor` removes expired environments and snapshots |

### Models

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| SQL models | `MODEL()` header with inline config | Jinja-templated SQL + YAML sidecar | `MODEL` DDL |
| Python models | Python nodes (assets, loaders, checks); no dataframe models | Pandas, PySpark, Snowpark, BigFrames | Pandas, PySpark, Snowpark, BigFrames |
| Custom materializations | Python with full framework hooks | Jinja-based | Python-based custom model kinds |
| Lifecycle hooks | Typed inline SQL, reusable parameterized SQL resources, and Python hooks with compile-time validation and `HookContext` | Jinja pre/post hooks | Python pre/post hooks |

### Python nodes

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Assets | `@asset` - external artifact production/observation | No | No |
| Checks | `@check` - Python validation of assets and loaders | No | No |
| Factories | `@factory` - programmatic node generation | No | No |
| Providers | Shared runtime services with name-based injection into nodes and hooks | No | No |

### dbt interoperability

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| dbt compatibility | Reads dbt manifests, coordinates dbt and SQLBuild selection, and supports SQLBuild models downstream | N/A | Jinja compatibility layer plus own macro system |

### Sources

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Source loaders | Python `@loader` functions with table/append/delete_insert/merge strategies | No (external to dbt) | No (external to SQLMesh) |
| Auto-load during builds | Managed sources loaded before dependent models | No | No |
| Source deferral | `--defer-sources-to` reads source data from another target | No | No |

### Other

| Feature | SQLBuild | dbt | SQLMesh |
|---------|----------|-----|---------|
| Reference syntax | `__ref()` - parses as valid SQL | `{{ ref() }}` - Jinja template | `model_name` with dependency tracking |
| Adapters | DuckDB, MotherDuck, Snowflake, BigQuery, Databricks, PostgreSQL, SQL Server, ClickHouse, SQLite | 30+ (community adapters) | DuckDB, Snowflake, BigQuery, Databricks, Spark, Redshift, Postgres, Trino, MySQL |
| State requirements | Stateless by default | manifest.json + target/ | Requires state store (local database or PostgreSQL for production) |
| Playground | `sqb playground` | Clone example repo | Example project |
| AI agent skills | `sqb skills` and `sqb rules skills` | No | No |
| Observability | Recall (SQL-queryable history, SQL, audits, output) and typed event sinks | Events/artifacts | Plans, state, and external observability |

## Where each tool fits

| Tool | Best for |
|------|----------|
| **SQLBuild** | Rigor-first SQL pipelines: compile-time verification, pre-promotion audit gating, multi-model tests, change-aware testing, safe refactoring, and local E2E replay by default. Opt into change-aware builds and warehouse-native state when full rebuilds get expensive, plus ingestion and Python nodes as the project grows. |
| **dbt** | The most widely adopted SQL transformation framework with the largest adapter and community ecosystem. |
| **SQLMesh** | State-managed pipelines with interval tracking and cross-dialect transpilation. |

See the [Roadmap](roadmap.md) for what comes next.
