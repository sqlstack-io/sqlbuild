# Native crates

SQLBuild's native code is a Cargo workspace that builds one Python extension module,
`sqlbuild._native`, and the `sqb`/`sqlbuild` executables in the `sqlbuild-cli` wheel. Only the
`sqlbuild-python*` binding crates know about Python; every other crate is plain Rust that can be
tested and benchmarked with `cargo test` alone.

| Crate | Responsibility |
|---|---|
| `sqlbuild-build-features` | No code. Enables, in the `sqb` build, the dependency features the extension build resolves, so Cargo compiles the crates both builds share (polyglot-sql, `sqlbuild-analysis`, `sqlbuild-rules` and the rest) once. `make check-build-features` (part of `make check-ci`) fails when the two builds resolve a shared crate differently and names the features to add. |
| `sqlbuild-build-identity` | The content identity of the native build: a hash of every workspace crate's sources, manifest and lockfile, behind one accessor. It rebuilds after any source edit, so only the top-level crates (`sqlbuild-python` and `sqlbuild-cli`) depend on it; they install the identity into `sqlbuild-rules` at startup, so the crates in between keep their incremental builds. |
| `sqlbuild-core` | Constants shared by several crates, the panic boundary that turns an unwinding native failure into a named compiler error, passive identity, diagnostic and SQL value types, text positions, and run-cost allocation with exact Python `decimal` default-context arithmetic and Snowflake query-history SQL. |
| `dagnet-cli` | Command dispatch, selector files, launcher forwarding, console replay, snapshot file copies, browser sign-in storage and development session shutdown. The host chooses its command table, cache checks, credential names and state directories. |
| `dagnet-core` | Domain-agnostic foundations every other crate may use: Python-compatible text helpers, compute logs, command output buffering and chunking, a JSON emitter whose output matches Python's `json.dumps` and `orjson` byte for byte, SHA-256 hex digests and POSIX path handling. Its only dependencies are `serde_json` and `sha2`. |
| `dagnet-discovery` | The project walk discovery shares: Python's `rglob`, `iterdir` and sort semantics over one cached listing per directory, names that are not valid UTF-8 kept distinct and shown as Python shows them, listings interrupted part way, and authored files read as Python's `read_text` reads them, with its `OSError` and `UnicodeDecodeError` fields on every platform. Also the graph walks over what discovery finds, generic over node keys and fallible neighbour lookups: reachability, directed paths, shortest paths, topological orders and the first cycle; and the static read of Python orchestration modules with the ruff parser: the calendars and sensors a module declares, the jobs they name and the conditions they select, imported from the authoring module its host names; the shape of Python node modules (top-level statements, imports, `main` delegation and `depends_on` uses) and where decorated definitions sit. It also reads TOML and YAML 1.2 (core schema and merge keys) into Python's value domain; errors carry their kind and position, and YAML outside the supported subset is an `Unsupported` error. |
| `dagnet-planner` | Stage 1 planning over a graph a host hands it by node index: the nodes a change invalidates downstream, through selected and unselected nodes alike, and the waves the selected nodes run in, each after the selected nodes upstream of it through unselected ones, or the nodes a cycle leaves over. Hosts call these pure helpers instead of walking the graph themselves. |
| `dagnet-engine` | The execution graph a host's build runs over: its edges, test checks, gates and `any_of` joins, how each node ended, and the one decision of whether a node runs, skips because an upstream failed or was not run, or keeps its last result, with the root that held it back. |
| `dagnet-python` | Register declaration locations, retry delays and output text handling on a host Python extension. The host supplies its own validation errors for retry policies. |
| `dagnet-selector-syntax` | The selector syntax `sqb` reads, parsed into kinds, values, `+` expansion and `a~b` paths or refused with its S-code. It has no dependencies, so the web UI runs the same parser as WebAssembly (`make ui-selector-wasm`). |
| `dagnet-cursor` | Microbatch cursor algebra: typed cursor values, grain flooring and stepping, half-open interval clamping, merging and batch splitting, timestamp text normalization and calendar durations, with Python `datetime` results and errors. Zones other than fixed offsets are resolved through a caller-supplied lookup. |
| `dagnet-process` | Proof that a live process owns a scheduler worker claim, and the only way to stop one: an inherited claim lock on Linux and macOS, checked through `/proc` and a pidfd or through libproc with a start-time recheck, and a private named Job object on Windows. It is the only crate allowed unsafe code, for those platform calls. |
| `sqlbuild-state` | Append-only warehouse state rows: content-addressed migration event IDs, typed event SQL literals and statements, and source freshness data-version normalization, hashing, equivalence, age policy and latest-state read SQL, byte-compatible with the rows Python wrote. |
| `dagnet-history` | Execution history: lifecycle event batch digests and conflicts, run projection, event and run cursors, filter and page validation, and the SQLite and PostgreSQL statements a host's history backends run. The host supplies its table prefix and state directory name through `HistoryNames`; SQLBuild's are `sqlbuild_` and `.sqlbuild`. |
| `dagnet-store` | A host's control store on SQLite or PostgreSQL: owned transactions under one writer lock and this process's writer gate, statement and session limits, change notification, writer-turn accounting, the session cut-offs its health probe reads, and the case and sentence of each failed operation's cause. The host supplies its table prefix, writer lock, change resolution, long-hold log line and server log through `StoreHost`; SQLBuild's prefix is `sqb_`. Its `test-support` feature exposes statement counts and a settable database clock to the host's own store tests. |
| `dagnet-auth` | Who a caller is: people and their sign-in names, password and OIDC sign-in with rate limits, browser sessions, CLI login handoffs, bearer tokens, service account keys and location credentials, and the security audit log with its retention, all in a host's `dagnet-store` control store. The host supplies its service key prefix; SQLBuild's is `sqbk_`. What a caller may do stays with the host. |
| `dagnet-control` | A host's scheduler: one elected scheduler per control store under a fenced, epoch-numbered lease, renewed on its own PostgreSQL session; cron schedules in IANA time zones with explicit fold and gap rules, and calendar schedules; and the ticks it decides from them, with stable IDs so a retried evaluation reproduces its decision. The host supplies its table prefix and server log through its `dagnet-store` host. |
| `dagnet-api` | A host's control API contract: the error body every refusal answers with, with its closed set of codes and the control database cause behind a 503; bounded JSON request bodies, gzip included; and the outbound client locations and workers call the server with, which checks the origin, warns once about plain HTTP, and names the host's release in the header the host chooses. |
| `dagnet-worker` | A worker's side of the control API: an outbox that queues a run's changes in order, refuses a second content under one event ID, and sends them in batches from its own thread; and requests retried while the control server is unreachable or busy, for at most the worker's grace period, named by the host's setting. |
| `sqlbuild-pysource` | Static reading of project Python source with the ruff parser: macro module structure, literal SQL arguments and string-literal edits. It never imports or runs user code; CPython stays the authority on whether a file is valid Python. |
| `sqlbuild-cache` | The shared native store every native cache uses (one atomically replaced, checksummed file per cache kind, keyed by content digests) and the one fingerprinting scheme for cache keys: the content digest and the project file fingerprint. |
| `sqlbuild-sqltext` | Lexical SQL text without polyglot: comment, quote and parenthesis scanning, the rules quote policy, model header tokenization and matching, static variable substitution, static reference extraction, and the general reference scan with table-function call arguments under each adapter's lexical rules. |
| `sqlbuild-config` | Typed project and local config readers for the fields discovery needs, over `dagnet-discovery`'s TOML and YAML readers. It also writes the workspace files `sqb playground` and `sqb skills` create from packaged templates and skills. |
| `sqlbuild-host` | The contract of the permanent Python edges as plain Rust: the catalogue of `sqlbuild._native_host` entries and the trait that resolves them, the per-thread compile timing collector with its process clock, the compile diagnostic sink, and the executor result types the Python result dataclasses and enums mirror. `sqlbuild-python` implements the traits. |
| `sqlbuild-discovery` | Native project discovery and the only implementation of the model, SQL test, scenario, source and schema file collections and the declaration layout, on top of `dagnet-discovery`'s project walk and file reading: parsing of authored files with Python's exact discovery messages. Results are plain data the Python discovery facade materialises. |
| `sqlbuild-scopes` | Declaration scopes, visibility, relationship grants, placement, report queries and the offline scope cache, including dialect-aware SQL-test and scenario scans. |
| `sqlbuild-model-config` | MODEL configuration, columns and audits, template expansion over caller values, and dynamic-column name patterns using Rust regex syntax. |
| `sqlbuild-render` | Macro call scanning, argument evaluation, expansion, splicing, memoisation and persistent call-store keys. Python executes user macro bodies at the extension boundary. |
| `sqlbuild-attachments` | Native attachment of tests, audits, sources, functions, scenarios and seeds, including argument merging, validation and audit policy resolution. Adapter value rendering remains an extension boundary. |
| `sqlbuild-sql-walk` | Native SQL scope walks over parsed SQLBabel statements, without polyglot: the columns a query reads outside its select list, clause by clause, through joins, CTEs and nested query levels, under each dialect's name resolution. `sqlbuild-analysis` routes and parses the SQL and calls it. |
| `sqlbuild-analysis` | SQL analysis over polyglot: query analysis, binding, semantic validation and usage, column references, type normalization, FAST/RICH lineage, SQL-test/scenario extraction and compiler-side assembly, and Snowflake cost statement classification and query-tag parsing. |
| `sqlbuild-rules` | Built-in rules and the rules engine, the custom-rule host, SQL lint, quality checks and formatting, rules configuration and the request models. Its caches and rule fingerprints key on the build identity the binary installs at startup. |
| `sqlbuild-refactor` | Native rename/move plans, contract-adoption edits, MODEL/SCHEMA/YAML text edits and atomic staging/commit with rollback. Shared scope placement delegates to the native scope implementation; user Python source inspection remains at the Python AST boundary. |
| `sqlbuild-project` | The compiled project as plain Rust: `CompiledProject` with the producers' facts and each resource's records (model inputs and schemas, compiled models and their analysis, sources, functions, audits and seeds), and what those records answer without Python, such as lineage rows, resolved namespaces and dependency keys. Values the host owns, such as user config and discovered files, and the views it builds lazily live in one slot per record, whose types `sqlbuild-python-project` supplies through the `ProjectHost` trait; reads that need Python stay in the bindings as extension traits. |
| `sqlbuild-cli` | The `sqb` and `sqlbuild` executables: `--version`, unchanged compiles replayed from the shared reuse store with Python's exact streams, exit code and compute log capture, and a handoff of every other invocation to the installed `sqlbuild-python` script. Built as its own wheel (`crates/sqlbuild-cli/pyproject.toml`). |
| `sqlbuild-load` | Plain Rust over SQLLoad's library (crates.io `sqlload`, without its CLI or bundled DuckDB): SQLBuild's source connections read into SQLLoad's connection types, with SQLLoad's checks and messages. Only the Python extension links it; `sqb` and `sqlbuild-config` stay free of SQLLoad. |
| `sqlbuild-python-base` | The base of the PyO3 bindings: native record, enum and error classes with their specs, registration, construction and field reads; keyword calls, imports, conversions and panics at the Python boundary; host entry calls; the process allocator; and the shared runtime the binding modules build on: the native store, compile context, diagnostics, progress and terminal text, warehouse access and orchestration reads. |
| `sqlbuild-python-front` | The front of the compile pipeline as PyO3 bindings, on top of `sqlbuild-python-base`: project discovery, model configuration and headers, scopes, macro rendering and authored values, SQL text, model attachment and the compile driver, cursors, contract and refactor facts, the warehouse state tables of consumption, observations and audit results, the execution history store and the resource costs table. |
| `sqlbuild-python-project` | The compiled project as PyO3 bindings, on top of `sqlbuild-python-front`: the project host and the Python views of compiled models, inputs and resources, the compiled-project snapshot, analysis classes and the analysis session, the project graph, references, lineage, fingerprints, contracts and semantic shapes, audit rendering, and the planner's identities, scope, selection, phases, fixture strategy and SQL test planning. |
| `sqlbuild-python-planner` | The plan layer as PyO3 bindings, on top of `sqlbuild-python-project`: execution plans and their entries, planner phases, change detection, migrations, reference and cursor resolution, scenarios, strategy and warehouse inspection, plus freshness, consumption, microbatches, observations, lifecycle events and plan output. |
| `sqlbuild-python-compile` | The compile layer as PyO3 bindings, on top of `sqlbuild-python-project` and beside `sqlbuild-python-planner`: the compile command and driver, input loops and compile-input attachment, project assembly, analysis and the analysis session, Rules, lineage, semantic checks, compile deltas and outputs, the DAG artifact, manifest, frontier, offline scope facts, SQL test glue and auditing. |
| `sqlbuild-python-output` | The output layer as PyO3 bindings, on top of `sqlbuild-python-planner` and beside `sqlbuild-python-compile`: build progress reporting, build result output and its documents, output capture and invocation records, cost telemetry, compute log storage and the Recall session and its stores. |
| `sqlbuild-python-load` | Loads on SQLLoad's engine as PyO3 bindings, on top of `sqlbuild-python-base` and `sqlbuild-load`: SQLBuild's warehouse connections as SQLLoad's caller sessions, each a Python `LoadSession`, and the runs that plan, apply and load a SQLLoad project through them on threads with a load's 8 MiB stack. |
| `sqlbuild-python` | The `_native` module: its Python classes and functions and the conversions from Python objects, on top of `sqlbuild-python-load`, `sqlbuild-python-output`, `sqlbuild-python-compile`, `sqlbuild-python-planner`, `sqlbuild-python-project`, `sqlbuild-python-front` and `sqlbuild-python-base`. |

## Layering

Dependencies point one way, from the top of this graph to the bottom:

```text
sqlbuild-python -> sqlbuild-python-output -> sqlbuild-python-compile -> sqlbuild-python-planner -> sqlbuild-python-project -> sqlbuild-python-front -> sqlbuild-python-base
  -> sqlbuild-project -> sqlbuild-refactor -> sqlbuild-rules -> sqlbuild-analysis -> sqlbuild-attachments
  -> sqlbuild-model-config -> sqlbuild-scopes -> sqlbuild-render -> sqlbuild-discovery -> sqlbuild-host
  -> sqlbuild-config -> sqlbuild-sqltext -> sqlbuild-cache -> sqlbuild-pysource -> sqlbuild-state -> sqlbuild-core
  -> dagnet-planner -> dagnet-engine -> dagnet-discovery -> dagnet-history -> dagnet-cursor -> dagnet-process -> dagnet-selector-syntax -> dagnet-core
sqlbuild-cli -> sqlbuild-cache, sqlbuild-core, sqlbuild-build-features, dagnet-process, dagnet-cli
dagnet-cli -> dagnet-core
sqlbuild-orchestration -> dagnet-worker -> dagnet-api
sqlbuild-orchestration -> dagnet-api, dagnet-control, dagnet-auth -> dagnet-store
sqlbuild-cli, sqlbuild-python, sqlbuild-python-project -> dagnet-api
sqlbuild-python, sqlbuild-cli -> sqlbuild-build-identity
sqlbuild-analysis -> dagnet-selector-syntax, sqlbuild-sql-walk
sqlbuild-python, sqlbuild-python-front, sqlbuild-python-output -> dagnet-python -> dagnet-core
```

`sqlbuild-scopes` reuses the macro scanner in `sqlbuild-render`; render itself depends only on
`sqlbuild-cache` and `sqlbuild-core`. Their place in the order fixes which crates may
use them. The JSON emitter
lives in `dagnet-core` so that any layer can produce text that must equal Python's
`json.dumps` output.

Each crate may depend only on crates below it, and may also skip layers. The order is declared
in `[workspace.metadata.native-layers]` in the workspace `Cargo.toml`, and
`make check-native-layering` (part of `make check-ci`) fails when:

- a crate depends on a crate that is not in an earlier layer, or a workspace crate is missing
  from the order;
- a crate not listed in `python-boundary` reaches `pyo3`, directly or through another package;
- a crate below `sqlbuild-analysis` reaches polyglot;
- a `core-prefix` crate (`dagnet-*`) reaches a `product-prefix` crate (`sqlbuild-*`), directly,
  as a dev or build dependency, or through another package, or names a `sqlbuild` feature in its
  manifest or in a `cfg(feature = ...)`.

The same check fails when the `sqlbuild-cli` and `sqlbuild-python` versions, the `pyproject.toml`
version and `.release-please-manifest.json` disagree, or when a workspace crate's `Cargo.lock`
entry carries a version other than its manifest's.

`fensu check` applies the Rust structure rules inside each crate: other crates use items through
`main/` entry points, `models.rs`, `types.rs` and `constants.rs`, not through `_helpers/`.

Inside `sqlbuild-python`, the custom rule XSB075 orders the `bindings/_helpers` modules in layers
that follow the planned crate split: shared Python plumbing (`infra`, which is almost all in
`sqlbuild-python-base`, which Cargo keeps below every other layer), then the glue of the lower
crates (`front`), the compiled project (`project`), planning and compilation as siblings (`plan`,
`compile`), command output (`output`), command handlers (`commands`) and registration
(`registry`). A module may import only from lower layers; `plan` and `compile` may not import each
other. `module_layers` in `fensu.toml` assigns every helper module a layer. `pending_budgets` is
empty: every import points down, and a new upward import fails the check.

## Dagnet core

The workspace uses [Dagnet](https://github.com/sqlstack-io/dagnet) for graph planning,
execution, the control store and shared API types. Pin the same Git revision in the workspace,
the UI selector's WebAssembly manifest and the UI package dependencies. Pin its matching
Python release in `pyproject.toml`. DagNet's `dagnet-smoke` test host plans and runs a
Python project without SQLBuild. Run an upstream crate's tests from the repository root with
`bash scripts/dagnet_cargo.sh test -p dagnet-discovery`.

| Host contribution | What the host supplies | SQLBuild's values |
|---|---|---|
| Product identity | Binary name, environment variable prefix, project directory, control store path and the `{prefix}` of every control-plane table and NOTIFY channel | `sqb`, `SQLBUILD_`, `.sqlbuild/`, `.sqlbuild/control.sqlite3`, `sqb_` (tables such as `sqb_runs`; channels `sqb_changes_<schema hash>` and `sqb_changes_probe_<schema hash>`) |
| Node, source and document kinds | The kinds its discovery emits into the shared graph, with their display names | SQL models, loaders, hooks, SQL tests and seeds under the kind names SQLBuild already stores, beside the core's assets and checks |
| Node runners | One `NodeRunner` per node kind it owns, registered before execution starts; the core's execution loop dispatches by `node_kind` | The SQL model, loader, hook, SQL test and seed runners |
| Store migrations | Its own migration component, versioned and checksummed separately from the core's components | The `sqb_` schema and its migrations |
| API routes | Extra `axum` routes merged into the core router, under the core's authentication and authorization | Catalog, cost and SQL routes |

The core's defaults never leak into a host: with SQLBuild as host, tables, channels, paths,
environment variables and CLI names stay exactly as they are.

### Python boundary

Dagnet ships its own Python extension. SQLBuild imports the engine, provider base,
declarations and execution limits from that distribution. Warehouse integration, signal
handling and SQL diagnostics use `sqlbuild._native`.

When a slice of SQLBuild moves behind a Dagnet stage entry point, the same pull request deletes
the fine-grained `sqlbuild-python-*` bindings it replaces; no compatibility shim keeps an old
binding alive. `native_functions` in `python-boundary.toml` holds the number of functions
`sqlbuild._native` exports, and `make check-native-stub` fails when the module exports more or
fewer: a migration lowers it, and new behaviour reaches Python through an existing entry point
rather than a new binding unless the pull request states why.

## Python module paths

`sqlbuild-python` and `sqlbuild-cli` import Python by module path strings. The repository test
`tests/unit/scripts/native_module_paths` (`scripts/native_module_paths`) keeps them honest:

- every `"sqlbuild...."` literal must be a complete dotted path that imports as a module or
  resolves as a module attribute; constants whose name contains `LOGGER` hold `logging`
  logger names and are not imported;
- attributes are checked where a literal module, or a module constant defined in the same file,
  is passed with a literal name to an import helper (`imported(py, MODULE, "name")`), to
  `import(MODULE)?.getattr("name")`, or written as a `("sqlbuild.module", "name")` pair;
- module paths are never built at runtime: a `format!` or `concat!` template may not start with
  `sqlbuild.` or with a `{..PACKAGE..}.`/`{..MODULE..}.` constant. Write the complete module
  path as a constant instead;
- every row of the host table (`entries` in `sqlbuild-host`) must resolve as an attribute of
  `sqlbuild._native_host`.

Staying-Python entry points (adapter, user code, executor and runtime, third-party and public
facade) are reached through the host table and `host_entry` in `sqlbuild-python-base`, which
imports only `sqlbuild._native_host`. Classes, enums, errors and functions `sqlbuild._native` registers are
reached through the typed registry of `sqlbuild-python-base` (`records` with `RecordId`,
`ErrorId` and `NativeAttr`), never by module path.

## Compiler

The compiler runs discovery, rendering and analysis natively. Generic compiler stages do not
rescue native failures through a Python implementation; user macros, custom rules and adapter
callbacks keep their explicit Python boundaries. A failing render raises its first error directly
and runs each macro call at most once; a divergence the bridge detects is reported as a native
stage mismatch. Because the macro-call store is always on, the
[macro determinism contract](../website/src/content/docs/docs/concepts/macros.mdx) applies to
every compile.

`make compiler-differential` runs the full per-PR corpus once and checks every output against
the goldens in `tests/goldens/compiler`, with stage captures and full discovery, render and
analysis coverage required. CI also runs it on Python 3.13 and 3.14, and compiles and builds a
playground project on Windows.

## Service credentials

Principal API tokens require an active service account at issuance and on every authenticated
request. Person sessions are a separate credential mechanism. Existing personal API-token rows
remain in storage for history but cannot authenticate; disabling a service account also
invalidates its tokens across replicas without a process-local cache. Location and run-claim
credentials retain their separate scopes and lifecycle checks.

## Individual node and check transitions

`NodeEventKind.FAILED` matches entry into failure; repeated failures do not retrigger it.
`RECOVERED` matches an actual successful execution after a failure of that same node/check,
location and target, independently of its job or whole-run outcome. `SUCCESS` still matches
each genuine successful execution. A prior start in the same worker claim is required:
cached, blocked or unexecuted work cannot create a failure or claim a recovery.

WARN is not failure. WARN, SKIPPED and CANCELLED do not clear an earlier actual failure;
cancellation remains in execution history but is not itself an active health problem.
Transitions are pure queries over immutable committed start/finish facts in storage order,
using the latest prior decisive execution, not a persisted mutable health flag. Cursor reset
recomputes the same transitions and existing run-key uniqueness prevents duplicate runs.
These consumers require individual committed node facts. Publishing Python checks into
worker snapshots and defining their frozen membership/retry behavior is a separate execution
boundary; the consumers do not infer check results from whole-build exit codes or diagnostic text.

## Control-plane live updates

`GET /api/locations/{location_id}/targets/{target}/changes` streams authenticated SSE
`changed` events containing only a `topic`. Location credentials retain their existing scope;
subscribers never receive another location's or target's invalidations. Topics are `runs`,
`run:<id>`, `ticks`, `snapshot:<location>` and `node_status:<target>`. Clients refetch the
corresponding REST resource rather than deriving application state from a notification.

Every 15 s the stream also sends a `keepalive` event with an empty object, which is not a change.
It is an event rather than an SSE comment because a browser's `EventSource` passes only events to
the page: a page that hears nothing for longer than that knows the stream died without closing,
as it can behind a proxy when the server restarts, and connects again.

Invalidations are deduplicated within the writing transaction. PostgreSQL publishes with
transactional `NOTIFY`, with each API replica holding a schema-isolated `LISTEN`; SQLite publishes
through an in-process broadcast immediately after successful COMMIT, even if the awaiting async
caller was cancelled. Rejected transactions publish nothing. Snapshot, run, trigger, sensor and
warehouse-ingestion owners mark their own changes without adding a second durable event log.

The first event, subscriber lag and restored PostgreSQL subscriptions emit `all`, requiring a
complete authorized REST refetch. There is no durable SSE cursor or replay guarantee. Recoverable
listener failures retry without stopping HTTP serving; fatal configuration/protocol failures remain
errors. Every event and 15-second keepalive revalidates the credential against the store. Revocation
invalidates active streams across replicas; expired or inactive credentials disclose no subsequent
changes. Server shutdown closes live streams instead of waiting indefinitely for their bodies.

## Local development supervisor

`sqb dev` runs the native API, scheduler and reloadable code location together. Its default
store is `.sqlbuild/control.sqlite3` in the canonical project directory. `--control-store-url`
selects another control store, `--target` overrides the configured target, `--port 0` chooses a
free port, and `--no-scheduler` leaves publication and reads active without launching runs.
This backend-only command does not serve a UI.

Authentication is disabled only for the explicit development listener on loopback. Host and Origin
checks reject browser cross-origin and DNS-rebinding requests; ordinary `sqb server` authentication
is unchanged. Development retains an opaque location identity per canonical project and target.
The spawned code location receives no control-store credentials and uses the ordinary HTTP
publication, reload and health paths; workers retain their ordinary run-scoped credentials.

Triggers start paused before scheduling can begin. Publication pauses newly introduced or revived
triggers in the same transaction as the snapshot, using ordinary audited operator facts rather
than rewriting code definitions. Reload preserves explicit operator changes to retained triggers.
`--triggers` skips these automatic pauses; it does not undo an operator's persisted pause.
SIGINT, SIGTERM or SIGHUP shuts down the scheduler, API streams and location interpreter together.

## Warehouse event identity

Fingerprint and source-freshness writers persist deterministic `event_id` values in nullable text
columns. Existing tables evolve additively; no predecessor rows are rewritten. Latest-state readers
retain their existing projections. IDs are lowercase SHA-256 hex over compact UTF-8 JSON arrays,
whose fixed namespace is independent of the package version:

| Table | Array fields, in order |
|---|---|
| `_sqlbuild_fingerprints` | `"sqlbuild.fingerprint.event.v1"`, node kind, node name, target database, target schema, target name, run ID, version hash |
| `_sqlbuild_source_freshness` | `"sqlbuild.source-freshness.event.v1"`, source name, target database, target schema, target name, run ID, observation time, strategy, value kind, value hash |

Nullable identity fields remain JSON null, distinct from empty strings. Freshness observation time
is normalized to UTC ISO text with six fractional digits and a `+00:00` offset. Retrying the same
observation retains its ID; another run or observation is distinct. Definitions, display values,
and future storage columns do not alter these identities.

The location history reader pages fingerprint and source-freshness observations without selecting
only the latest row. It is read-only, including local database connections: it neither creates
databases nor evolves tables. A target can select `catalog_connection = "catalog"` from named
connections; project and local settings for that name resolve independently, with normal secret
expansion and adapter defaults. Project, local and target writer credentials are never overlaid or
used to fill missing catalog credentials. Without the override, reads use the target's normal
connection. Local target overrides select the catalog name through the normal target precedence;
unknown names and blank or non-string selections are configuration errors.
Fingerprint definitions and metadata use the existing storage decoder;
raw storage values remain the keyset cursor, separate from decoded UTC timestamps and text.
Fingerprint and source-freshness ingestion preserve warehouse IDs, scoped by location, target and
physical state table. Only missing or NULL IDs use fixed legacy fields, never a hash of an evolving
full row. Bounded pages of at most 100 observations commit atomically under the current location
session and snapshot generation, and repeated pages are idempotent. Fingerprint legacy IDs are
SHA-256 over a compact JSON array: `"sqlbuild.fingerprint.legacy.v1"`, node kind/name, target
database/schema/name, run ID, definition hash, version hash, schema fingerprint, exact definition,
metadata JSON text and UTC observation time (six fractional digits, `+00:00`).

Fingerprint events retain their warehouse `definition_hash` unchanged. This is a semantic token
hash: SQL with different whitespace, comments or keyword case can share it. The separate
`definition_text_hash` references the existing immutable `sqb_source_texts` store, keyed by SHA-256
of the exact UTF-8 bytes and using its existing compressed encoding. Identical bytes share a body;
semantic-hash-equivalent SQL variants remain lossless. Event JSON omits the definition body, and
the event and its referenced body commit or roll back together. Rebuilding the mirror by replaying
history preserves source identities and definitions; no warehouse mutation is involved.

A history read can hold an
inclusive observation-time lower bound fixed across pages, independently of the row-key cursor.
SQLite's SQL prefilter includes the boundary day and its predecessor so legacy separators, variable
fractional precision and writer offsets crossing a UTC date remain readable; decoded UTC timestamps
enforce the exact bound. Other adapters prefilter at whole-second precision. Continuation follows
the raw row count: even an empty decoded page can have more rows to inspect. Ingestion and per-hash
definition storage are separate from this read-only transport. Automatic polling,
watermark/overlap management and deletion reconciliation are separate location-sync responsibilities,
not implemented by the page reader.

## Working on the crates

- Tests live next to the module they cover; run them for one crate with
  `cargo test -p <crate>` or for all crates with `cargo test --workspace`.
- The build identity (`sqlbuild._native.BUILD_IDENTITY`) hashes the sources of every crate in
  this directory, so editing any crate invalidates the native caches keyed on it.
- maturin builds `crates/sqlbuild-python`; the release version lives in the `sqlbuild-cli` and
  `sqlbuild-python` manifests. Every other crate inherits the fixed `[workspace.package]` version,
  because a crate's version is part of its Cargo build identity: a shared release version would
  recompile every crate after each release. Read the release version from those two crates, not
  from `CARGO_PKG_VERSION` in a lower crate.
