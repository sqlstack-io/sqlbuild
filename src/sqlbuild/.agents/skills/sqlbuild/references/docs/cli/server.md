<!-- generated-by: sqlbuild skills -->

# sqb server

> Run the control server, scheduler, and direct control-database administration commands.

Online: https://sqlbuild.com/docs/cli/server/

`sqb server` runs the SQLBuild Web UI, control API, and scheduler without loading project Python.
`sqb admin` administers the control database directly on the server's host, and `sqb control`
calls a running server over HTTPS using your [`sqb login`](login.md) session.

```bash
sqb server --config server.toml
```

See [Server operations](../concepts/orchestration/server.md) for full `server.toml` configuration,
authentication (passwords, reverse proxy, OIDC, service accounts, project roles), health endpoints,
webhooks, retention, run output, backups, and upgrades. See
[Plans and ad-hoc runs](../concepts/orchestration/ui.md) for offline plan previews and ad-hoc
commands, and [Location health and sync](../concepts/orchestration/health-and-sync.md) for health
verdicts, published SQL, and warehouse syncing.

## Server and scheduler commands

| Command | Purpose |
| --- | --- |
| `sqb server --config server.toml` | Run the control API, Web UI, and built-in scheduler |
| `sqb server --config server.toml migrate --dry-run` | Preview pending control-database schema migrations |
| `sqb server --config server.toml migrate` | Apply control-database migrations and exit |
| `sqb scheduler --config server.toml` | Run a standalone scheduler against the same control database and sandbox workers |

CLI flags (such as `--host`, `--port`, `--database-env`, and retention flags) override values in
`server.toml`. Run `sqb server --help` for the complete flag list.

## `sqb admin`

`sqb admin` operates directly on the control database (read from `SQLBUILD_CONTROL_DATABASE_URL`
or the file `SQLBUILD_CONTROL_DATABASE_URL_FILE` names, or pass `--database-env NAME` if
`server.toml` uses another variable). Pass `--json` or `--verbose`
after the subcommand name.

| Command | Purpose |
| --- | --- |
| `sqb admin create-location NAME` | Register a code location (`--json` prints its `location_id`) |
| `sqb admin issue-location-token LOCATION_ID --expires-at RFC3339` | Issue a bearer token for `sqb location-worker serve` (prints secret only on stdout) |
| `sqb admin rotate-token TOKEN_ID` | Rotate a location bearer token (prints secret only on stdout); optional `--overlap-minutes` (up to `1440`) keeps the old token working |
| `sqb admin create-service-account NAME --role ROLE` | Create a service account (`viewer`, `operator`, `developer`, or `admin`) and print its `sqbk_` key (`--description`, `--key-from-env VAR`) |
| `sqb admin rotate-service-account NAME` | Rotate a service account key (optional `--overlap-minutes`, max `1440`) |
| `sqb admin disable-service-account NAME` / `enable-service-account NAME` | Disable or re-enable a service account's keys |
| `sqb admin list-service-accounts` | List service accounts, roles, and key prefixes |
| `sqb admin create-principal ...` | Pre-create a principal for `[oidc.identities]` or `[trusted_proxy.identities]` |
| `sqb admin cancel-run RUN_ID` | Cancel a queued or running run (or a member of a group run); `--force` kills the run process of a run already being cancelled |
| `sqb admin confirm-stopped RUN_ID --reason "..."` | Confirm a lost run's warehouse statements stopped, clearing every node it still blocks ([Clear a lost run's block](../concepts/orchestration/server.md#clear-a-lost-runs-block)) |
| `sqb admin change-trigger TRIGGER_ID enable --event-id UUID --reason "..."` | Turn a trigger on; a paused sensor with missed events also needs `--catch-up` or `--skip`, as does `reset-default` when it turns one on ([Sensors](../concepts/orchestration/sensors.md#pausing-and-turning-a-sensor-back-on)) |
| `sqb admin change-trigger TRIGGER_ID skip-event --event ID --event-id UUID --reason "..."` | Mark one stuck sensor event delivered without running the sensor |
| `sqb admin location-work ...` | Inspect queued/active work for a location |

Commands that issue a token or key print only the secret to stdout (so `VALUE="$(sqb admin ...)"`
captures it) and write status to stderr.

## `sqb control`

Call a running server from scripts or the terminal using your [`sqb login`](login.md)
session (pass `--ca-cert PATH` for a private CA):

| Command | Purpose |
| --- | --- |
| `sqb control sql NODE_KEY --server URL --location-id UUID --target TARGET` | Print raw and compiled SQL as JSON for one exact node (`view.sql` required); see [Inspect published SQL](../concepts/orchestration/health-and-sync.md#inspect-published-sql) |
| `sqb control sync --server URL --location-id UUID --target TARGET` | Queue an immediate warehouse history sync (`Developer` or `Admin` required); see [Sync from the warehouse now](../concepts/orchestration/health-and-sync.md#sync-from-the-warehouse-now) |
