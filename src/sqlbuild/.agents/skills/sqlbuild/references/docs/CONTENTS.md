<!-- generated-by: sqlbuild skills -->

# SQLBuild documentation index

Bundled copies of every page on the SQLBuild documentation site, matching the installed SQLBuild version. Open only the page you need.

## Getting Started

- [Introduction](index.md) (`index`) - The warehouse that keeps up. SQL and Python pipelines that change as fast as your code.
- [Quickstart](quickstart.md) (`quickstart`) - Get a SQLBuild project running locally with DuckDB in under a minute.
- [Set up a project](project-setup.md) (`project-setup`) - Connect a SQLBuild project to your warehouse with dev and prod targets and a personal local file.
- [Using SQLBuild with dbt](concepts/dbt-compatibility/overview.md) (`concepts/dbt-compatibility/overview`) - Run dbt and SQLBuild side by side with coordinated selection and SQLBuild models downstream.
- [Selection](concepts/dbt-compatibility/selection.md) (`concepts/dbt-compatibility/selection`) - How select and exclude flags route work across the dbt and SQLBuild graphs.
- [Adding SQLBuild models](concepts/dbt-compatibility/adding-sqlbuild-models.md) (`concepts/dbt-compatibility/adding-sqlbuild-models`) - Grow into SQLBuild's own models, tests, audits, and scenarios downstream of your dbt project.
- [SQLBuild vs dbt](compare/dbt.md) (`compare/dbt`) - dbt unit-tests one model. SQLBuild tests the whole pipeline.
- [SQLBuild vs SQLMesh](compare/sqlmesh.md) (`compare/sqlmesh`) - SQLMesh needs a state database. SQLBuild keeps its state in your warehouse.
- [SQLBuild vs Bruin](compare/bruin.md) (`compare/bruin`) - Bruin runs your SQL. SQLBuild reads it as one graph and checks it before anything runs.
- [Feature Comparison](feature-comparison.md) (`feature-comparison`) - Feature comparison between SQLBuild, dbt, and SQLMesh.
- [Roadmap](roadmap.md) (`roadmap`) - What's coming next in SQLBuild.
- [Benchmarks](benchmarks.md) (`benchmarks`) - SQLBuild against dbt v2, SQLMesh and Bruin on the same generated project: cold, unchanged and edited.

## Build models

- [Models](concepts/models.md) (`concepts/models`) - SQL model anatomy, references, dependencies, and the model documentation guide.
- [Materializations](concepts/models/materializations.md) (`concepts/models/materializations`) - Choose how SQLBuild persists model output.
- [Hooks](concepts/models/hooks.md) (`concepts/models/hooks`) - Run SQL or Python lifecycle hooks around model materialization.
- [SQL Hooks](concepts/models/hooks/sql.md) (`concepts/models/hooks/sql`) - Define, parameterize, compile, and invoke reusable or inline SQL lifecycle hooks.
- [Python Hooks](concepts/models/hooks/python.md) (`concepts/models/hooks/python`) - Define Python lifecycle hooks with runtime context, providers, SQL access, and skips.
- [Sources](concepts/sources.md) (`concepts/sources`) - Declare external data inputs for your pipeline.
- [Loading Data](concepts/loading-data.md) (`concepts/loading-data`) - Choose how data gets into your warehouse: a load, a Python loader, or a loader that writes its own table.
- [Seeds](concepts/seeds.md) (`concepts/seeds`) - Load static CSV data into your pipeline as tables.
- [Incremental Models](concepts/incremental.md) (`concepts/incremental`) - Cursor-based incremental strategies, microbatch execution, and backfill policies.
- [Repeated keys](concepts/repeated-keys.md) (`concepts/repeated-keys`) - What a keyed incremental write does when its rows repeat a key, and how newest_by picks one.
- [Snapshots (SCD Type 2)](concepts/snapshots.md) (`concepts/snapshots`) - Preserve row history over time using SCD Type 2 semantics with timestamp or check-based change detection.
- [Dynamic models](concepts/models/dynamic.md) (`concepts/models/dynamic`) - Let the warehouse keep a model up to date on a schedule, paused safely while builds run.
- [Model sinks](concepts/models/sinks.md) (`concepts/models/sinks`) - Declare where a model's table is delivered on each target, checked when the project compiles.
- [Functions](concepts/functions.md) (`concepts/functions`) - User-defined functions and table functions managed as part of your project.
- [Macros](concepts/macros.md) (`concepts/macros`) - Reuse SQL with typed SQL macros, or generate it with Python macros when it needs logic.
- [SQL Macros](concepts/macros/sql-macros.md) (`concepts/macros/sql-macros`) - Write typed, logic-free SQL fragments that the compiler checks and sees inside.
- [SQL macro reference](concepts/macros/sql-macro-reference.md) (`concepts/macros/sql-macro-reference`) - Literal positions, relation slot reads and mappings, call checks and result types for SQL macros.
- [Python Macros](concepts/macros/python-macros.md) (`concepts/macros/python-macros`) - Write Python functions that generate SQL at compile time when the SQL needs logic.
- [Python Macro Composition and Context](concepts/macros/composition-and-context.md) (`concepts/macros/composition-and-context`) - Compose Python macros through imports, and use adapter, target, constants and enums.
- [Variables and placeholders](concepts/interpolation.md) (`concepts/interpolation`) - How SQLBuild processes variables, context, and dynamic content in SQL and config.
- [Enums](concepts/enums.md) (`concepts/enums`) - Define a fixed set of named string or integer values and use them safely in SQL.
- [Constants](concepts/constants.md) (`concepts/constants`) - Define reusable compiler-validated values and reference them safely from SQL.
- [Collections and Rendering](concepts/constants/collections-and-rendering.md) (`concepts/constants/collections-and-rendering`) - Define list, set, and object constants and control their adapter-specific SQL rendering.
- [Enum Model Contracts](concepts/enums/model-contracts.md) (`concepts/enums/model-contracts`) - Use an enum as a portable model-column domain with generated accepted-value validation.
- [Model-Private Values](concepts/model-private-values.md) (`concepts/model-private-values`) - Keep enums and constants inside one model when no other resource should use them.
- [Selectors](concepts/selectors.md) (`concepts/selectors`) - Target specific models, paths, tags, or DAG subsets with select and exclude flags.

## Python nodes

- [Python nodes](concepts/python-nodes/overview.md) (`concepts/python-nodes/overview`) - Loaders, assets, and checks as first-class nodes in the SQLBuild graph.
- [Loaders](concepts/python-nodes/loaders.md) (`concepts/python-nodes/loaders`) - Load external data into source tables with Python functions.
- [Assets](concepts/python-nodes/assets.md) (`concepts/python-nodes/assets`) - Run Python computation, side effects and external artifacts as nodes in the SQLBuild graph.
- [Checks](concepts/python-nodes/checks.md) (`concepts/python-nodes/checks`) - Validate assets, loaders, and SQL relations with Python checks.
- [Factories](concepts/python-nodes/factories.md) (`concepts/python-nodes/factories`) - Generate Python nodes programmatically with @factory.
- [Discovered nodes](concepts/python-nodes/discovered-nodes.md) (`concepts/python-nodes/discovered-nodes`) - Run a Python asset once per item an external system lists, with @discover and @asset(for_each=...).
- [Providers](concepts/python-nodes/providers.md) (`concepts/python-nodes/providers`) - Shared runtime services for Python nodes and hooks.
- [SQL References](concepts/python-nodes/sql-references.md) (`concepts/python-nodes/sql-references`) - Read SQL models, sources, and seeds from Python nodes without creating SQL dependencies.

## Testing

- [Unit tests](concepts/testing.md) (`concepts/testing`) - Check a model's logic on rows you write, by mocking its inputs and comparing its output.
- [Scenarios](concepts/scenarios.md) (`concepts/scenarios`) - End-to-end tests that build real project graphs against coherent fixture data.
- [Audits](concepts/audits.md) (`concepts/audits`) - Violation and measurement checks that gate data and record quality outcomes.
- [Data Diffs](concepts/diff.md) (`concepts/diff`) - Compare schemas and data between targets to validate changes before they reach production.

## Correctness

- [What sqb compile checks](concepts/semantic-compilation.md) (`concepts/semantic-compilation`) - Offline reference, semantic and type checks that sqb compile runs before any warehouse work.
- [Contracts](concepts/models/contracts.md) (`concepts/models/contracts`) - Say which columns a model promises to output, and when SQLBuild checks them.
- [Type Enforcement](concepts/models/type-enforcement.md) (`concepts/models/type-enforcement`) - Understand declared model types, static checks, and runtime casting.
- [Reusable column schemas](concepts/models/schemas.md) (`concepts/models/schemas`) - Declare a model's columns in its header, or once in a SCHEMA() that many models share.
- [Declared keys](concepts/models/keys.md) (`concepts/models/keys`) - Declare a model's primary and foreign keys and let SQLBuild audit them on every build.
- [Semantic layer](concepts/semantic-layer.md) (`concepts/semantic-layer`) - Declare a model's dimensions, metrics and time dimension in its MODEL() header, and let SQLBuild check them at compile.
- [Rules](concepts/rules.md) (`concepts/rules`) - Turn repeated SQL and project review decisions into compiler-enforced requirements.
- [Configuration and selection](concepts/rules/configuration-and-selection.md) (`concepts/rules/configuration-and-selection`) - Select built-in and custom Rules by exact code or family prefix.
- [Findings and exceptions](concepts/rules/findings-and-exceptions.md) (`concepts/rules/findings-and-exceptions`) - Understand Rule diagnostics and record intentional exceptions safely.
- [Python Rules](concepts/rules/python-rules.md) (`concepts/rules/python-rules`) - Check the project's Python for annotations, imports, function shape and the layout of python/nodes/.
- [Orchestration Rules](concepts/rules/orchestration-rules.md) (`concepts/rules/orchestration-rules`) - Keep job and sensor selections from listing nodes one by one.
- [Performance Rules](concepts/rules/performance-rules.md) (`concepts/rules/performance-rules`) - Catch semi-structured payloads that repeat on every row and multiply storage and scan cost.
- [Named-decision Rules](concepts/rules/named-decision-rules.md) (`concepts/rules/named-decision-rules`) - Require enums and constants instead of bare strings, numbers and dates in comparisons.
- [Execution and caching](concepts/rules/execution-and-caching.md) (`concepts/rules/execution-and-caching`) - Understand Rule enforcement order, focused runs, and dependency-aware reuse.
- [Custom Rules](concepts/rules/custom-rules/overview.md) (`concepts/rules/custom-rules/overview`) - Define repository-owned checks with one typed Python API.
- [RuleContext and compiler facts](concepts/rules/custom-rules/rule-context.md) (`concepts/rules/custom-rules/rule-context`) - Inspect stable compiler-owned facts and opt into lazy SQL AST access.
- [Testing and deterministic Rules](concepts/rules/custom-rules/testing-and-determinism.md) (`concepts/rules/custom-rules/testing-and-determinism`) - Test custom findings and keep implementations safe for dependency-aware caching.
- [Published-layer Rules](concepts/rules/published-layer-rules.md) (`concepts/rules/published-layer-rules`) - Keep each domain's published layer free of consumer-specific variants.

## Ship

- [Planning and change detection](concepts/planning.md) (`concepts/planning`) - How SQLBuild explains build work, detects changes, and chooses safe model actions.
- [Replay decisions](concepts/planning/replay-decisions.md) (`concepts/planning/replay-decisions`) - How much history each model reprocesses: decided by its own change and its own replay_on_change, never inherited from upstream.
- [Source freshness](concepts/planning/source-freshness.md) (`concepts/planning/source-freshness`) - Observe external source changes and propagate them through planning.
- [Selection and staleness](concepts/planning/selection-and-staleness.md) (`concepts/planning/selection-and-staleness`) - How selection interacts with --changed, stale upstreams, and missing dependencies.
- [Column Lineage](concepts/column-lineage.md) (`concepts/column-lineage`) - Trace individual columns through your SQL pipeline offline at compile time.

## Web UI

- [Web UI](concepts/ui.md) (`concepts/ui`) - Explore lineage, inspect compiled SQL and checks, preview plans, follow run timelines, and operate jobs in the browser.
- [Plans and ad-hoc runs](concepts/orchestration/ui.md) (`concepts/orchestration/ui`) - Preview build plans offline, launch ad-hoc sqb commands, rerun failed nodes, and check flag permissions in the Web UI and control API.
- [Location health and sync](concepts/orchestration/health-and-sync.md) (`concepts/orchestration/health-and-sync`) - Monitor location health verdicts, acknowledge attention items, sync warehouse history, and inspect published SQL.

## Orchestration

- [Orchestration](concepts/orchestration.md) (`concepts/orchestration`) - Declare jobs, job groups, schedules, calendars and sensors, and run them with the SQLBuild server and Web UI.
- [Jobs](concepts/orchestration/jobs.md) (`concepts/orchestration/jobs`) - Declare build, clone, and janitor jobs, per-job settings, overlap, retries, and run process container limits.
- [Job groups](concepts/orchestration/job-groups.md) (`concepts/orchestration/job-groups`) - Run dependent jobs as one coordinated run with failure policies and version pinning.
- [Schedules and calendars](concepts/orchestration/schedules-and-calendars.md) (`concepts/orchestration/schedules-and-calendars`) - Run jobs and job groups on cron schedules or dynamic Python calendars.
- [Sensors](concepts/orchestration/sensors.md) (`concepts/orchestration/sensors`) - React to runs, nodes, checks, source freshness, platform events, or external polls.
- [Concurrency](concepts/concurrency.md) (`concepts/concurrency`) - Choose how many models and runs SQLBuild works on at once: concurrency, slots, write claims, overlap and job concurrency limits.
- [Server operations](concepts/orchestration/server.md) (`concepts/orchestration/server`) - Configure the SQLBuild control server: the control database, run process limits, job concurrency caps, health, webhooks, retention, run output, backup, and upgrades.
- [Server access](concepts/orchestration/server-access.md) (`concepts/orchestration/server-access`) - Sign people in to the SQLBuild control server with passwords, a reverse proxy, or OIDC groups, give scripts service accounts, and define project roles.

## Refactor

- [Refactoring](concepts/refactoring.md) (`concepts/refactoring`) - Rename and move models and columns, keep their warehouse history, and keep old names working.
- [Model migrations](concepts/models/migrations.md) (`concepts/models/migrations`) - Keep a renamed model's history, and keep its old name working for a while.
- [Column migrations](concepts/models/column-migrations.md) (`concepts/models/column-migrations`) - Keep a column's history when you rename it in an incremental or snapshot model.

## Investigate

- [Recall](concepts/observability/recall.md) (`concepts/observability/recall`) - The local history of every command: what ran, what it executed, and what it printed.
- [Sharing Recall in ClickHouse](concepts/observability/recall-clickhouse.md) (`concepts/observability/recall-clickhouse`) - Keep one Recall history for a team or CI in ClickHouse: users, grants, setup, retention and reading.
- [Observability](concepts/observability.md) (`concepts/observability`) - Find out what a run did, or send its events to your own systems.
- [Execution history](concepts/observability/execution-history.md) (`concepts/observability/execution-history`) - Store and query lifecycle events and run history from Python, with SQLite locally or PostgreSQL when deployed.
- [Event Sinks](concepts/observability/event-sinks.md) (`concepts/observability/event-sinks`) - Export lifecycle facts and command output through project-owned providers.

## Advanced

- [Declaration scopes](concepts/declaration-scopes.md) (`concepts/declaration-scopes`) - Limit enums, constants, macros, audits, schemas, and named hooks to the parts of a project that use them.
- [How Visibility Works](concepts/declaration-scopes/visibility.md) (`concepts/declaration-scopes/visibility`) - See which enums, constants, and macros are available to each SQL file.
- [Where to Put Declarations](concepts/declaration-scopes/placement.md) (`concepts/declaration-scopes/placement`) - Choose the narrowest folder that contains every real use.
- [Scope Explorer](concepts/declaration-scopes/explorer.md) (`concepts/declaration-scopes/explorer`) - Inspect visibility, explain resolution, browse declarations, and preview moves offline.

## Adapters

- [Adapters](concepts/adapters.md) (`concepts/adapters`) - Supported database engines and their connection configuration.
- [Snowflake](concepts/adapters/snowflake.md) (`concepts/adapters/snowflake`) - Snowflake adapter configuration for SQLBuild.
- [DuckDB](concepts/adapters/duckdb.md) (`concepts/adapters/duckdb`) - DuckDB adapter configuration for SQLBuild.
- [MotherDuck](concepts/adapters/motherduck.md) (`concepts/adapters/motherduck`) - MotherDuck adapter configuration for SQLBuild.
- [PostgreSQL](concepts/adapters/postgres.md) (`concepts/adapters/postgres`) - PostgreSQL adapter configuration for SQLBuild.
- [SQLite](concepts/adapters/sqlite.md) (`concepts/adapters/sqlite`) - SQLite adapter configuration, capabilities and limits for SQLBuild.
- [BigQuery](concepts/adapters/bigquery.md) (`concepts/adapters/bigquery`) - BigQuery adapter configuration for SQLBuild.
- [Databricks](concepts/adapters/databricks.md) (`concepts/adapters/databricks`) - Databricks adapter configuration for SQLBuild.
- [SQL Server](concepts/adapters/sqlserver.md) (`concepts/adapters/sqlserver`) - Microsoft SQL Server adapter configuration for SQLBuild.
- [ClickHouse](concepts/adapters/clickhouse.md) (`concepts/adapters/clickhouse`) - ClickHouse adapter configuration for SQLBuild.
- [Custom adapters](concepts/adapters/custom.md) (`concepts/adapters/custom`) - Extend a built-in adapter or write one for another database engine in Python.

## Integrations

- [Dagster](integrations/dagster.md) (`integrations/dagster`) - Orchestrate SQLBuild pipelines with Dagster scheduling, retries, and asset UI.
- [API Reference](integrations/dagster-reference.md) (`integrations/dagster-reference`) - Dagster integration classes, decorators, and translator hooks.
- [Rivers](integrations/rivers.md) (`integrations/rivers`) - Orchestrate SQLBuild pipelines with Rivers scheduling, jobs, and asset tracking.

## Reference

- [Configuration reference](concepts/project-configuration.md) (`concepts/project-configuration`) - Every key in sqlbuild_project.toml and sqlbuild_local.toml.
- [Configuration folder](concepts/project-config-folder.md) (`concepts/project-config-folder`) - Split connections, targets, defaults and rules out of sqlbuild_project.toml.
- [Configuration](concepts/models/configuration.md) (`concepts/models/configuration`) - MODEL() header fields and SQL-analysis controls.
- [Testing reference](concepts/testing-reference.md) (`concepts/testing-reference`) - Test modes, parameterized cases, cursor windows, cost guards and time limits for SQL unit tests.
- [Naming rules](concepts/resource-identities.md) (`concepts/resource-identities`) - Names of models, tests, macros and other SQLBuild resources are lowercase snake_case.

## CLI Reference

- [sqb init](cli/init.md) (`cli/init`) - Scaffold a new SQLBuild project.
- [sqb playground](cli/playground.md) (`cli/playground`) - Create a self-contained SQLBuild project to explore locally.
- [sqb skills](cli/skills.md) (`cli/skills`) - Install SQLBuild skill files for AI coding agents.
- [sqb debug](cli/debug.md) (`cli/debug`) - Validate project configuration and test the warehouse connection.
- [sqb compile](cli/compile.md) (`cli/compile`) - Compile models into resolved SQL, validate contracts, and write target artifacts - fully offline.
- [sqb format](cli/format.md) (`cli/format`) - Apply canonical SQLBuild SQL formatting.
- [sqb test](cli/test.md) (`cli/test`) - Run SQL unit tests, multi-model tests and the project's Python tests in isolation.
- [sqb scenario](cli/scenario.md) (`cli/scenario`) - Run end-to-end scenario tests locally with DuckDB or against the warehouse.
- [sqb lineage](cli/lineage.md) (`cli/lineage`) - Explore model and column-level dependency graphs from the command line.
- [sqb scope](cli/scope.md) (`cli/scope`) - Inspect declaration visibility, usage, placement, and move impact offline.
- [sqb rename and sqb mv](cli/rename.md) (`cli/rename`) - Rename or move a model, or rename a column, and update every reference in one verified step.
- [sqb rules](cli/rules.md) (`cli/rules`) - List, inspect, or run compiler-integrated Rules and generate project guidance.
- [sqb contract](cli/contract.md) (`cli/contract`) - Compare or generate repository contracts from physical warehouse schemas.
- [sqb plan](cli/plan.md) (`cli/plan`) - Preview what SQLBuild will do before executing.
- [sqb build](cli/build.md) (`cli/build`) - Compile, plan, and execute the selected build lifecycle.
- [sqb load](cli/load.md) (`cli/load`) - Run loads and loaders into the warehouse.
- [sqb seed](cli/seed.md) (`cli/seed`) - Load seed CSV files into the warehouse.
- [sqb audit](cli/audit.md) (`cli/audit`) - Run data quality audits in isolation.
- [sqb check](cli/check.md) (`cli/check`) - Run Python checks against assets and loaders.
- [sqb freshness](cli/freshness.md) (`cli/freshness`) - Observe source freshness without writing state.
- [sqb diff](cli/diff.md) (`cli/diff`) - Compare schemas and data between targets.
- [sqb review](cli/review.md) (`cli/review`) - Build what a branch changed in a temporary schema, test it, compare it with a target and report.
- [sqb clone](cli/clone.md) (`cli/clone`) - Copy model relations between configured targets.
- [sqb janitor](cli/janitor.md) (`cli/janitor`) - Archive and then delete stale warehouse relations.
- [sqb recall](cli/recall.md) (`cli/recall`) - Query the recorded history of past invocations.
- [sqb query](cli/query.md) (`cli/query`) - Run ad hoc SQL queries against the project database.
- [sqb metrics](cli/metrics.md) (`cli/metrics`) - List the project's metrics, compile metric queries to SQL and answer them with SQLMetric.
- [sqb preview](cli/preview.md) (`cli/preview`) - Run one model's query read-only and show its first rows.
- [sqb clean](cli/clean.md) (`cli/clean`) - Remove compiled artifacts from the target directory.
- [sqb dag](cli/dag.md) (`cli/dag`) - Generate the static DAG artifact for Dagster and other integrations.
- [sqb dbt](cli/dbt.md) (`cli/dbt`) - Coordinate dbt and SQLBuild projects.
- [sqb server](cli/server.md) (`cli/server`) - Run the control server, scheduler, and direct control-database administration commands.
- [sqb location-worker and sqb location](cli/location.md) (`cli/location`) - Serve a code location that publishes a project to the server, check its health, and ask it to publish again.
- [sqb dev](cli/dev.md) (`cli/dev`) - Run the server, scheduler and a reloading code location for one project on your machine.
- [sqb login and logout](cli/login.md) (`cli/login`) - Authorize a bounded CLI session through your server's browser sign-in.
- [sqb runs and logs](cli/runs.md) (`cli/runs`) - Find a server run, see what failed, and read or follow its output from the terminal.
- [sqb sensor try](cli/sensor.md) (`cli/sensor`) - Call a sensor's function from your local code with a real event, without starting runs.
