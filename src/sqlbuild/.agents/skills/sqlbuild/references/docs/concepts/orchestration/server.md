<!-- generated-by: sqlbuild skills -->

# Server operations

> Configure the SQLBuild control server: authentication, project roles, worker limits, pools, health, webhooks, retention, run output, backup, and upgrades.

Online: https://sqlbuild.com/docs/concepts/orchestration/server/

## Contents

- Configure the server
- Authentication and access
- Worker limits, pools, and resilience
- Health and platform events
- Retention and run output
- Backup and upgrade

The control server (`sqb server --config server.toml`) serves the Web UI, API, and scheduler
without loading project Python. Code locations publish compiled snapshots to it and workers run
builds on its behalf. See [`sqb server`](../../cli/server.md) for CLI flags and `sqb admin` commands.

## Configure the server

`server.toml` is read once at start-up; restart the server after editing it. CLI flags override the
file, and an unknown section or key stops the server at start-up. Keep secrets in environment
variables rather than in `server.toml`.

```toml
[server]
host = "0.0.0.0"
port = 8000
default_role = "viewer"

[retention]
run_log_days = 7

[trusted_proxy]
origin = "https://control.example.com"
trusted_peers = ["10.0.0.5"]

[[launchers.docker]]
location = "orders"
target = "development"
server_url = "http://server:8000"
max_workers = 2
socket = "/var/run/docker.sock"
location_container = "orders-location"
executable = "/usr/local/bin/sqb"
```

| Section | Keys |
| --- | --- |
| `[server]` | `host` (`127.0.0.1`), `port` (`8000`), `database_env` (`SQLBUILD_CONTROL_DATABASE_URL`), `database_connections` (10 plus 2 per launcher worker), `password_origin`, `default_role` (`none`), `scheduler` (`true`), `attention_snooze` (`"24h"`), `stale_claim_timeout` (`"30m"`, at least `"15m"`), `slow_request_ms` (`1000`), `snapshot_cache` (`"512MiB"`), `allow_anonymous_republish` (`false`) |
| `[server.anonymous_republish_locations]` | A location ID per key, `true` or `false`, overriding `allow_anonymous_republish` for that location |
| `[retention]` | `statistics_days`, `audit_days`, `snapshot_count`, `run_log_days`, `run_log_count`, `state_history_versions`, `run_output_days`, `snapshot_files_days` |
| `[output]` | `store`, `max_bytes_per_run` |
| `[oidc]` | `origin`, `issuer`, `client_id`, `identities`, optional `client_secret_env`, `certificate_authority`, `groups_claim`, `group_roles` |
| `[trusted_proxy]` | `origin`, optional `trusted_peers` (`127.0.0.1`, `::1`), `allowed_hosts`, `username_header` (`X-SQB-User`), `display_name_header`, `email_header`, `unknown_users` (`provision_viewer`), `proxy_logout_url`, `identities` |
| `[[launchers.docker]]` | `location`, `target`, `server_url`, `max_workers`, `socket`, `location_container`, `executable`, optional `run`, `pool_caps`, `launch_retry` |
| `[[launchers.local]]` | `location`, `target`, `server_url`, `max_workers`, absolute `project_dir` and `executable`, optional `pool_caps` |

`database_connections` sets the size of the server's PostgreSQL connection pool. The default grows
with the launchers' `max_workers` and is lowered to fit the database's `max_connections` less its
reserved connections. A value you set that doesn't fit stops start-up with an error naming both.

Create each launcher's location with `sqb admin create-location <name>` before starting the server.
Workers load their target's [env file](../project-configuration.md#env-file) at start-up;
variables already in the launcher environment win.

### Serve over HTTPS

`sqb server` serves plain HTTP. Terminate TLS at a reverse proxy in front of it and pass the
`https://` URL to code locations, workers, `sqb login`, and service-account clients. Connections to
non-loopback `http://` URLs print a warning because bearer tokens and API keys travel unencrypted.

## Authentication and access

Choose one human sign-in method (`password_origin`, `[oidc]`, or `[trusted_proxy]`); they cannot be
combined.

### Passwords

With `[server] password_origin` set, someone with `user.manage` adds users under **People → Add
person** (minimum 12-character initial password; users can change it after signing in).

### Reverse proxy (`[trusted_proxy]`)

A reverse proxy (nginx, Apache, etc.) can authenticate users and forward identity headers. The
server trusts those headers only from socket peers in `trusted_peers` (never `X-Forwarded-For`), so
firewall the server port or bind it to `127.0.0.1`.

```toml
[trusted_proxy]
origin = "https://control.example.com"
username_header = "X-SQB-User"
display_name_header = "X-SQB-Display-Name"
proxy_logout_url = "https://sign-in.example.com/logout"
```

- Always have the proxy explicitly set `username_header` and set or unset optional
  `display_name_header` / `email_header` on every request so browsers cannot spoof them.
- Usernames are case-insensitive (1–128 chars of `a-z`, `0-9`, `.`, `_`, `@`, `+`, `-`).
- `unknown_users = "provision_viewer"` (default) auto-creates new users as `viewer`; `"reject"`
  refuses unknown users. Bind existing principals under `[trusted_proxy.identities]`.
- Set `allowed_hosts` if the proxy preserves another `Host` header. Browser writes require
  `X-SQB-CSRF` or matching `Origin`.
- The live-update SSE stream sends `Cache-Control: no-cache, no-transform` and `X-Accel-Buffering:
  no` with 15s keep-alives so proxies do not buffer or compress it.
- `sqb login` still requires an `https://` URL; code locations and workers use bearer tokens.

### OIDC groups (beta)

Map signed ID-token group claims to roles in `[oidc]` (groups grant roles only to users listed in
`[oidc.identities]` and never grant `admin`):

```toml
[oidc]
origin = "https://control.example.com"
issuer = "https://login.example.com"
client_id = "orders-control"
groups_claim = "groups"

[[oidc.group_roles]]
group = "orders-operators"
role = "operator"
location_id = "0190c3c1-6b2f-7c3d-8e44-5f1a2b3c4d5e"
```

Groups are refreshed on each sign-in; editing `group_roles` and restarting the server takes effect
immediately. Servers sharing a control database must use identical `[oidc]` settings.

### Service accounts

Use service accounts for scripts and CI pipelines (`Authorization: Bearer $SQB_SERVICE_KEY`). Keys
start with `sqbk_` and are shown only once on creation or rotation:

```bash
sqb admin create-service-account orders-deploy --role developer --description "Release pipeline"
```

| Command | Effect |
| --- | --- |
| `sqb admin create-service-account NAME --role ROLE` | Creates an account (`viewer`, `operator`, `developer`, or `admin`) and prints its key (or import one with `--key-from-env VAR`) |
| `sqb admin rotate-service-account NAME` | Issues a new key; optional `--overlap-minutes` (up to `1440`) keeps the previous key working |
| `sqb admin disable-service-account NAME` / `enable-service-account NAME` | Revokes or restores the account's keys |
| `sqb admin list-service-accounts` | Lists accounts, roles, and key prefixes |

Service accounts do not inherit `default_role`, cannot sign in to the browser or `sqb login`, and
log all actions in the security audit log.

### Republish without credentials

Let deploy scripts ask a location to [republish](../../cli/location.md#republish) without an API key or
`sqb login` session, over HTTP or HTTPS:

```toml
[server]
allow_anonymous_republish = true

# Optional: each listed location's own answer, overriding the setting above
[server.anonymous_republish_locations]
"0193f3a4-7c1e-7b2a-9d4e-5f6a7b8c9d0e" = false
```

- Only the server's `server.toml` sets either key, so only whoever runs the server can open a
  location. Projects and locations can't.
- An open location takes a republish request, its status read and its discovered-sets read without
  credentials. Every other route and UI action needs the same sign-in and permissions as before.
- A request that carries a key, a session or a cookie is checked as usual, and a bad one is refused.
- The audit log and the location record each anonymous request's reason and the caller's address as
  `anonymous from <address>`.

### Define project roles

Declare node-scoped roles in `roles.toml` at the project root. `sqb location publish` resolves
selectors on each publish and applies updated grants immediately:

```toml
[roles.orders_support]
description = "Answer order questions"

[[roles.orders_support.grants]]
nodes = ["tag:orders"]
permissions = ["view.sql", "run.adhoc"]

[[roles.orders_support.grants]]
nodes = ["tag:orders,tag:pii"]
permissions = ["view.evidence"]
```

- Selectors follow job `select` grammar; administrative permissions (`user.manage`, `role.assign`,
  `audit.view`) are rejected.
- `job.run`, `run.rerun`, `run.rewrite_history`, and ad-hoc commands require the permission on every
  affected node (or every node of the target for `janitor`). Catalog, statistics, provider, and
  run-list pages require `view` on every node of the publication.
- `trigger.toggle` and `sensor.reset_cursor` require permission on every node the schedule's job
  writes (or every node of the target for sensors). `location.republish` covers republishing.
- Assign a project role via `POST /api/admin/roles` using the role key. Grants add up across roles.

## Worker limits, pools, and resilience

### Limit worker containers

Docker workers inherit their location container's limits unless overridden by `[launchers.docker.run]`
or a job's `[resources]` (`resources` > launcher `run` > location container, capped by
`max_memory`):

```toml
[launchers.docker.run]
memory = "1g"
cpus = 1
pids = 512
max_memory = "4g"
```

| Key | Launcher `run` | Job `resources` | Value |
| --- | --- | --- | --- |
| `memory` | Yes | Yes | Bytes or size string (`"512m"`, `"2g"`) |
| `cpus` | Yes | Yes | Positive number (`0.5`, `2`) |
| `pids` | Yes | Yes | Positive integer max processes |
| `cgroup_parent` | Yes | No | Parent cgroup |
| `max_memory` | Yes | No | Ceiling for any job's `resources.memory` |

Local launchers ignore `[resources]`.

### Cap pools

Lower a project [pool](../concurrency.md#jobs-sharing-something-else-pools) limit for one
launcher in `server.toml` (caps only lower limits; a job requesting more than the cap runs alone in
that pool):

```toml
[launchers.local.pool_caps]
warehouse_heavy = 1
```

### Retry worker launches

When the Docker or Podman API doesn't answer while a run's worker starts (a refused or reset
connection, a timeout, or a `5xx`), the run keeps its place and launches again after a back-off,
recording each wait on the run. A cancel ends a waiting run at once. Once the attempts run out, the
run fails with reason `launcher_unavailable`. Set these keys under `[launchers.docker.launch_retry]`;
the defaults rarely need changing, and each `_seconds` value is at most `86400`:

| Key | Default | Meaning |
| --- | --- | --- |
| `max_attempts` | `5` | Launch attempts, the first included |
| `initial_delay_seconds` | `5` | Wait before the second attempt |
| `backoff_multiplier` | `2` | Growth of each later wait |
| `max_delay_seconds` | `60` | Longest single wait |
| `max_elapsed_seconds` | `180` | No attempt starts later than this after the first failure |
| `jitter` | `true` | Wait a random time up to each delay |

### Worker outages and server restarts

- **Server unreachable:** workers keep running and buffer results for
  `SQLBUILD_WORKER_CONTROL_GRACE` (default `5m`, range `1s`–`8m`). Docker workers survive server
  restarts and are adopted when the server returns. If the grace period expires, the worker cancels
  running statements, fails the run, and leaves its logs on the worker host.
- **Interrupted launch:** if the server stops or loses the scheduler lease after it claims a Docker
  run but before the worker's container starts, the run keeps its place and launches again with a
  new run token, which locks out the earlier one. After three interrupted launches the run fails
  with reason `launch_failed`. A container that has started is never started again.
- **Lost worker:** if a worker stops before finishing (or is silent for 10 minutes), the server
  marks in-flight nodes `failed` (`R013`) and unreached nodes `not_run`, releasing write claims only
  after the worker exits. A cancelled worker killed for not stopping in time ends the same way, with
  its in-flight nodes `cancelled`.
- **Taking over a lost run's nodes:** its warehouse statements may outlive the worker, so the next
  run to write one of those nodes first cancels the lost run's statements, found by their run tag
  and warehouse user. Runs that take over no such node never look. When the warehouse can't confirm
  they stopped, the node is blocked; see [Clear a lost run's block](#clear-a-lost-runs-block).
- **Stopping the server:** `SIGINT`, `SIGTERM`, or `SIGHUP` stops scheduling, asks local workers to
  cancel in-flight statements cleanly, records outcomes, and releases claims. A second signal forces
  immediate exit.

### Clear a lost run's block

When the warehouse can't confirm a lost run's statements stopped, for example because the
credentials can't list that user's statements, a run that writes one of its nodes fails that node
with `R015` without writing it, and stops. The message says why and when the block clears.

The block always clears by itself:

| The lost run's warehouse | Block clears |
| --- | --- |
| BigQuery, with `max_duration` set, which stops every job at that deadline itself | 5 minutes after that deadline |
| Anything else | `stale_claim_timeout` after the run was marked lost (default `30m`) |

To clear it sooner, check the warehouse's query history, then confirm the statements stopped. This
clears every node the lost run blocks, and records who confirmed it, why, and from where:

```bash
sqb admin confirm-stopped 0193f0c2-7d4e-7a51-9b2e-5a1c3f8d9e10 --reason "Query history shows nothing running"
```

In the UI, the **Claims** tab of **Maintenance** lists the selected location's lost runs still blocking nodes, with
when it was lost, when its block clears, and the warehouse user whose query history to check.
**Confirm stopped** appears there, on the lost run's page and on a run that failed for it, for
anyone with `run.cancel`. It lists the nodes it clears and stays disabled until you type the run's
short ID and a reason. A statement still running when you confirm can overwrite what the next run writes.

## Health and platform events

### Health endpoints

| Path | Auth | Purpose |
| --- | --- | --- |
| `/livez` | None | `200 ok` while the process is running (use for load-balancer liveness) |
| `/api/health` | None | `200` when all components are healthy, `503` if degraded/unavailable (use for monitoring) |
| `/api/health/details` | `user.manage` | Control database location, detailed causes, failed request IDs, and the route or background work holding the writer lock for over 5 s |

`/api/health` tracks the server, control database, scheduler, Docker launcher, locations (degraded
after 90s silent), and event webhooks. The scheduler fails when it loses its lease three times in a
row in the same step, naming the step, and recovers once it completes another cycle; the cycle that
only finds the lease gone doesn't count. A step that runs with under 10 s of lease left logs
`scheduler_step_near_lease_end` with the step, run ID and time left. If the control database is
unreachable at start-up, the
server still answers `/livez`, `/api/health`, and the UI Status page, returning `503` for API calls
until the database reconnects. PostgreSQL server sessions enforce a 5-minute statement timeout and
2-minute idle-in-transaction timeout (30 minutes for migrations and publications).

### Find slow API requests

The server writes one line to its log for each API request that takes `slow_request_ms` (default
`1000`) or longer, with where the time went, including a request that ended unanswered. Set it to
`0` to log every request. A write that holds the control database's writer lock for over 5 s, which
makes every other write wait, logs `long_writer_hold operation=<route or background work> held_ms=<ms>`
when it ends, and a write that gave up waiting names the operation that held the lock.

```text
slow_request method=GET route=/api/control/locations/{location_id}/targets/{target}/nodes path=/api/control/locations/0193.../targets/prod/nodes status=200 duration_ms=1840 bytes=482113 person=0192... request=0193... decode_wait_ms=1210 decoded_nodes=3412 decoded_mib=41.7 store_statements=4 store_ms=35
```

| Field | Meaning |
| --- | --- |
| `route`, `path` | The route template and the requested path; query strings are never logged |
| `status`, `bytes` | The response status and body size before compression, or `-` for a streamed body or a request that ended unanswered, such as when the client disconnected |
| `duration_ms` | Time until the response started; sending the body afterwards isn't counted |
| `person`, `request` | The signed-in person's ID and the response's `x-request-id`, or `-` |
| `decode_wait_ms` | Time spent waiting while other reads used the server's memory budget for decoding whole snapshots; waiting for another read's decode of the same snapshot isn't counted |
| `decoded_nodes`, `decoded_mib` | Nodes of whole snapshots this request decoded, and their compressed size; a snapshot already decoded and cached counts nothing |
| `store_statements`, `store_ms` | Control database statements the request ran, failed ones included, and their total time; waiting for a connection and committing aren't counted |

Pages that read a whole snapshot, such as Jobs and node pages, share the snapshots the server has
already decoded, up to `snapshot_cache` (default `"512MiB"`) of estimated decoded size. Past it, the
least recently read snapshot is dropped, and its next reader decodes it again; the two most
recently read snapshots are always kept, however large. Raise it when the server serves many
targets or development sessions and `decoded_nodes` appears on most slow requests. Every 5 minutes
in which `sqb server` or `sqb scheduler` read snapshots, it logs one summary line:

```text
snapshot_cache hits=412 misses=6 evictions=1 held_snapshots=5 held_mib=290.4 capacity_mib=512.0 decode_wait_ms=0
```

`misses` counts decodes, including each new publication's background decode; `evictions` counts
snapshots dropped for room, and `decode_wait_ms` is the time reads waited for the decode budget.

### Receive platform events

Set `SQLBUILD_PLATFORM_WEBHOOK_URL` in the server environment to `POST` JSON platform events
at-least-once and in order (deduplicate by `event_id` / `Idempotency-Key`; non-`2xx` or 10s timeout
retries every 5s and marks webhook forwarding degraded). Set
`SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL` for security audit events.

| `kind` | Sent when | Key fields |
| --- | --- | --- |
| `heartbeat` | Every 30s from each server process (`sqb server`, `sqb scheduler`, `sqb dev`) | `replica_id` (also the scheduler lease holder's ID), `store_bytes`, `scheduler`, `version` |
| `scheduler_no_leader` | No replica holds the scheduler lease | — |
| `tick_overdue` | Schedule tick is late | `trigger_id`, `scheduled_for` |
| `calendar_horizon_low` | Running calendar has ≤1 day of dates left | `trigger_id`, `refresh_at`, `horizon_end` |
| `location_broken` | No instance reported for >90s | `location_id`, `target`, `last_seen_at` |
| `location_failing` | Load, change plan, discovery, or connection check failed | `location_id`, `target`, `state`, `failed_at`, `error`, `serving_generation` |
| `launch_failed` | Starting a worker failed | `run_id`, `claim_id`, `code` |
| `run_failed` | Job, group, or ad-hoc run ended `failed` | See [Fields of `run_failed`](#fields-of-run_failed) |
| `trigger_skipped` | Scheduler skipped an unreadable trigger or failed sensor | `trigger_id`, `snapshot_id`, `reason` |
| `sensor_rechecked` | Sensor state unreadable; rechecked from scratch | `trigger_id`, `snapshot_id`, `evaluation_id` |
| `calendar_times_dropped` | Publish dropped due calendar times | `trigger_id`, `snapshot_id`, `times` |
| `unreadable_event_skipped` | Webhook or sensor skipped an unreadable stored event | `storage_id`, `event_id`, `event_type`, `location_id`, `target`, `reason` |
| `control_session_cut_off` | Control DB terminated an overdue/idle session | `idle`, `cut_at`, `error` |
| `recall_prune_soon` | Oldest run waiting for a target's Recall store is halfway to deletion | `location_id`, `target`, `missing`, `oldest_missing_at`, `prunes_at` |
| `recall_run_lost` | A run's log was deleted before the target's Recall store held it | `location_id`, `target`, `run_id`, `job_key`, `ended_at` |
| `version_skipped` | A job group member started on an older snapshot than one published since | `location_id`, `target`, `job_group_run_id`, `run_id`, `job_key`, `skipped_generation`, `started_generation`, `reason_code`, `message` |

#### Fields of `run_failed`

A failed job group run emits one `run_failed` with `run_kind: "job_group"` (using `root_failures` to group
causes and blocked jobs) plus one per failed member job. `run_failed` is delivered to the webhook
and [`platform_event` sensors](sensors.md).

A member that ends `blocked` (none of its own nodes failed, but some were skipped because another
member's failed) emits `run_blocked` instead, with the same fields: `outcome` is `blocked` and
`root_failures` lists the root failures that held it back, and is empty when only a cancelled
member held it back. `run_blocked` reaches only `platform_event` sensors that list
`PlatformEventKind.RUN_BLOCKED`; the webhook never receives it.

| Field | Meaning |
| --- | --- |
| `run_id`, `run_kind`, `job_key`, `location_id`, `target`, `outcome` | Run identity (`job`, `job_group`, or `adhoc`; `job_key` is `null` for ad-hoc) and target |
| `url` | UI link to the run (`null` without a sign-in origin) |
| `trigger` | `{ kind, name, person }` (`schedule`, `sensor`, `manual`, or `api`) |
| `started_at`, `ended_at`, `duration_ms` | Execution timing (`null` if never started) |
| `error` | Run-level error (`phase`, `code`, `message`) when no node/audit error explains failure |
| `failed_nodes`, `failed_node_count` | First 20 failed nodes (`node_key`, `error_code`, `message`, `path`, `phase`, `url`, `logs_url`) and total count |
| `failed_audits`, `failed_audit_count` | First 20 blocking audit failures (`name`, `node_key`, `sqlstate`, `message`, `failing_rows`) and total count |
| `succeeded_node_count`, `skipped_node_count`, `skipped_nodes` | Counts and first 20 skipped node keys |
| `upstream_skipped_node_count` | Skipped nodes whose cause another member job built (`0` outside a group run) |
| `root_failures`, `root_failure_count` | Group runs: first 20 root failures (`job_key`, `node_key`, `blocked_jobs`, `blocked_nodes`, `blocked_node_count`). Blocked members: the ones that held them back. Empty for other runs |
| `skipped_versions` | Group runs: versions members passed over (`generation`, `job_key`, `reason_code`, `message`). Empty for other runs |

Messages are redacted and truncated to 2,000 characters.

## Retention and run output

### Set retention

Configure retention in `[retention]` in `server.toml` (all keys accept `1`–`65535`; servers sharing
a control database should use identical values):

| Data | `[retention]` key | CLI flag | Default |
| --- | --- | --- | --- |
| Hourly warehouse statistics | `statistics_days` | `--statistics-retention-days` | `90` |
| Security audit records | `audit_days` | `--audit-retention-days` | `400` |
| Published snapshots per location/target | `snapshot_count` | `--snapshot-retention-count` | `10` |
| Finished run logs (age) | `run_log_days` | `--run-log-retention-days` | `14` |
| Finished run logs (count per location/target) | `run_log_count` | `--run-log-retention-count` | `200` (ignored when Recall is enabled on the target) |
| Synced builds and audit results per node | `state_history_versions` | `--state-history-retention-versions` | `5` (SQLite), `20` (PostgreSQL) |
| Finished run output | `run_output_days` | — | `run_log_days` |
| Local launcher snapshot file copies | `snapshot_files_days` | `--snapshot-files-retention-days` | `7` |
| Covered/skipped schedule ticks | — | — | `30` days (fixed) |

Audit records are retained past `audit_days` while pending delivery to the audit webhook or
referenced by a retained run's retry. Deleting a run's log removes its statements, SQL, and output
while keeping the run summary and node statuses.

### Keep run output

Run stdout and stderr are stored outside the control database in `[output]`:

```toml
[output]
store = "file:///var/lib/sqlbuild/output"
max_bytes_per_run = "20GB"
```

- `store` accepts a local directory (`file:///path`) or an S3 prefix (`s3://bucket/prefix`). By
  default it uses an `output` folder beside a SQLite control store, or
  `~/.local/state/sqlbuild/output` (or `$XDG_STATE_HOME/sqlbuild/output`) with PostgreSQL.
- Mount a persistent volume for local stores inside containers, and give separate control databases
  separate store paths. Use S3 when multiple server replicas share one PostgreSQL database.
- `max_bytes_per_run` caps stored bytes per run (default unlimited), keeping the first and last
  halves when exceeded.
- Reading run output requires `view.evidence` on every node the run selected; searches and downloads
  are recorded in the security audit log.

## Backup and upgrade

### Back up the control database

| Store | Backup command | Online? |
| --- | --- | --- |
| SQLite | `sqlite3 control.sqlite3 ".backup '/backups/control.sqlite3'"` | Yes |
| SQLite | Copy database file + `-wal` file together | No (stop server first) |
| PostgreSQL | `pg_dump` | Yes |

Never copy a SQLite file without its `-wal` file. Stop the server before restoring, and remove any
stale `-wal` / `-shm` files alongside a restored SQLite file.

### Upgrade

Always upgrade the server before its code locations and workers, and back up the control database
first (older releases cannot open a migrated schema):

1. Pause schedules and sensors, and let active runs finish or cancel them.
2. Stop all `sqb server` and `sqb scheduler` processes.
3. Optionally preview schema changes with `sqb server migrate --dry-run` (or apply them with
   `sqb server migrate`).
4. Start the upgraded server and scheduler.
5. Upgrade and restart every code location so each republishes on the new release.
6. Resume schedules and sensors.

Running a worker or location newer than the server fails with an upgrade prompt, and a newer
location stops its warehouse history sync with `upgrade the server before its locations`. A worker
older than the server refuses job and group runs, and other runs that use newer request fields, until
its location is upgraded, so upgrade every code location straight after the server.
