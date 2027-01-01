<!-- generated-by: sqlbuild skills -->

# sqb location-worker and sqb location

> Serve a code location that publishes a project to the server, check its health, and ask it to publish again.

Online: https://sqlbuild.com/docs/cli/location/

## Contents

- Check a location's health
- Provide settings and secrets
- Republish

`sqb location-worker serve` runs a code location: it compiles the project in its own Python
environment, publishes it to the server, publishes again when the project changes, and runs the
work the server sends it. `sqb location` checks a location's health and asks it to publish again:

```bash
export SQLBUILD_LOCATION_TOKEN=...
sqb location-worker serve --server https://control.example.com --location-id "$LOCATION_ID" --target production
```

With a separate `sqb server`, keep a SQLite control database and a local
[output folder](../concepts/orchestration/server.md#keep-run-output) outside the project or under
the project's `.sqlbuild` folder. Otherwise the location treats their writes as project edits.

Create the location and its token with `sqb admin create-location orders` and
`sqb admin issue-location-token` on the server's host. The token is the only thing on stdout, so
`export SQLBUILD_LOCATION_TOKEN="$(sqb admin issue-location-token "$LOCATION_ID" --expires-at "$EXPIRY")"`
captures it. The location reads it from `SQLBUILD_LOCATION_TOKEN` when it starts and never opens
the control database.

To replace the token without stopping the location, run
`sqb admin rotate-token "$TOKEN_ID" --overlap-minutes 30`. The old token keeps working for those
minutes (up to `1440`), so you can set `SQLBUILD_LOCATION_TOKEN` to the new one and restart the
location before the old one stops. Without `--overlap-minutes`, the old token stops at once.

## Check a location's health

Ask the server how a location and target are doing, for example from a container health check:

```bash
sqb location health --server https://control.example.com --location-id "$LOCATION_ID" --target production
```

```json
{"location_id":"01a1d7ff-0b3a-7631-ba35-e44d44d072f2","target":"production","state":"healthy"}
```

| `state` | Meaning | Exit code |
| --- | --- | --- |
| `starting` | The newest instance checked in but hasn't finished its first load | `3` |
| `publishing` | The newest instance compiled its first load and is sending it to the server, then checking its warehouse connection | `3` |
| `healthy` | An instance checked in within 90 seconds and its last load published | `0` |
| `degraded` | The warehouse connection check after the last load failed | `1` |
| `missing_secrets` | A provider [secret](../concepts/python-nodes/providers.md#secrets) is unset in the location's environment, and the target's [`allow_missing_secrets`](../concepts/project-configuration.md#allowed-missing-secrets) doesn't list the provider, so runs that use it fail | `1` |
| `change_plan_failed` | The location's plan of what changed on the current snapshot failed, so the UI's **Build what changed** and the nodes' changed state are unknown | `1` |
| `discovery_failed` | A [discover function](../concepts/python-nodes/discovered-nodes.md) failed at the last publication, so its set serves its last good items, or none | `1` |
| `falling_back` | The last load failed, so runs use the previous snapshot | `1` |
| `broken` | No instance has checked in for 90 seconds | `1` |

Only `healthy` exits `0`. The command exits `2` when it cannot read the state: the server is unreachable, or the token is
missing, expired or for another location. It needs the location's token, not a person's sign-in.

The state is the newest instance's: the one that started last among those that checked in within
90 seconds. Until its first load compiles it is `starting`, then `publishing` while it sends the
compiled project to the server and checks its warehouse connection, whatever an earlier instance
loaded, so a deploy that restarts the location and polls `sqb location health` until it exits `0`
waits for the new code. Once that load finishes, the state comes from it: `falling_back` if it failed, otherwise `healthy` or one of the
states above. For an instance that started more than 7 days ago, whose first reports are no longer
kept, the state comes from the location's newest reports of any instance.

A container health check asks whether the location is alive, not whether the newest code has
loaded: pass `--allow-starting`, which exits `0` while the state is `starting` or `publishing` and
leaves every other exit code as it is. Whether a deploy's new code loaded is the deploy's cutover
check: poll `sqb location health` without the flag until it exits `0`. A Compose health check for
the location service, as the shipped `compose.yml` has:

```yaml
healthcheck:
  test: [CMD, sqb, location, health, --allow-starting, --server, "http://server:8000", --location-id, "${SQLBUILD_LOCATION_ID}", --target, development]
  interval: 30s
  start_period: 60s
```

A Quadlet unit uses the same command in `HealthCmd=`.

A `falling_back` location still runs scheduled jobs from its last good snapshot. Restarting it
does not fix the failed load; fix the project and deploy it again. A location that keeps checking in
but can't get its next generation number from the server can't load new code either: after three
failed lookups in a row it reports a failed load with the lookup's error, so it is `falling_back`
until a later publication succeeds. Plan previews on it fail at once
with the load's error instead of waiting for the location.

A location that checks in but is `falling_back`, `change_plan_failed`, `discovery_failed` or
`degraded` appears in the UI banner, on Overview under **Needs attention**, and emits a
[`location_failing` platform event](../concepts/orchestration/server.md#receive-platform-events)
once per failure.

Loading a project is a full compile, as [`sqb compile`](compile.md) runs it, including the
configured [Rules](../concepts/rules.md). A Rule finding fails the load like any other compile
error: nothing is published, and the location's output and its page in the UI show the findings:

```text
Compile failed: 1 rule finding
sql/models/orders.sql:2:8 [SQBRMODEL102] SELECT * is allowed only inside dependency import CTEs
```

Runs and plan previews on a published snapshot don't evaluate the Rules again; they passed when it
loaded. After a SQLBuild upgrade that adds Rules to a family you select, a location keeps running
its last good snapshot until the project passes them.

A `missing_secrets` location publishes and runs jobs whose nodes have their secrets. Each time it
publishes it reports the providers missing secrets, with their variables and the nodes that use
them, and prints them in its output. Its page in the UI lists them, and the Overview shows the
problem. A run that needs one fails those nodes with `D012` before connecting to the warehouse and
skips the nodes that read them. Set the missing variables in its env file and republish it (under
`sqb dev`, press `r`), or set them in the environment it was started with and restart it;
`sqb debug` in the location lists them too. A provider the target allows to miss its
secrets shows as a note on the location's page instead.

## Provide settings and secrets

A location reads provider settings from its environment and from the project's
[env file](../concepts/project-configuration.md#env-file), which it reads again before each
compile, plan preview and republish.
For a deployment, point the target at a file outside the project:

```toml
[targets.production]
env_file = "/etc/opt/sqlbuild/sqlbuild.env"
```

The location stops at start-up with an error naming the file when it doesn't exist. For the keys
the file sets, its values win over the container or service environment, so a rotated secret only
needs a change to the file: the next compile, plan preview and run use it without a restart. Each
[run process](server.md) reads the file when its run starts. When the warehouse refuses the
credentials or the login expires while the location reads warehouse history, it reads the file
again and reconnects once.

## Republish

Ask a served location to compile and publish again, for example after a deploy of a system its
[discover functions](../concepts/python-nodes/discovered-nodes.md) read from. Every discover
function runs, as with `r` in `sqb dev`.

With an API key, from the environment and never an argument, the server may be `http://` or
`https://`, so a server on a private network needs no TLS:

```bash
export SQLBUILD_API_KEY=...
sqb location republish --server http://control.internal.example.com:8000 --location-id "$LOCATION_ID" \
  --target production --reason "fulfilment 0.58.0 deployed" --wait
```

A key sent over plain HTTP to another host prints one warning, because anyone on the network path
can read it. Without `SQLBUILD_API_KEY` the command uses your [`sqb login`](login.md) session,
which needs `https://` unless [both sides allow plain HTTP](login.md#sign-in-to-a-plain-http-server);
`--ca-cert` trusts a private CA for it. Without either, it sends the request
without credentials, which a server
[open to republish without credentials](#republish-without-credentials) accepts.

| Outcome | Exit code |
| --- | --- |
| Accepted, without `--wait`; or published | `0` |
| The publish failed, or no location took the request within 15 minutes | `1` |
| The request was refused or got no answer, or `--wait` ended after `--timeout` seconds (default 600) | `2` |

The JSON result has `requested_by`, `requested_at` and `state` (`pending`, `published`, `failed` or
`expired`), with `snapshot_id` after a publish or `error` after a failed one.

The same request with `curl`:

```bash
BASE="http://control.internal.example.com:8000/api/control/locations/$LOCATION_ID/targets/production"
REQUEST_ID=$(uuidgen)

curl --fail -X POST "$BASE/republish?wait=10" \
  -H "Authorization: Bearer $SQLBUILD_API_KEY" -H "Content-Type: application/json" \
  -d "{\"request_id\": \"$REQUEST_ID\", \"reason\": \"fulfilment 0.58.0 deployed\"}"

# While the state is pending, ask again
curl --fail "$BASE/republish/$REQUEST_ID?wait=10" -H "Authorization: Bearer $SQLBUILD_API_KEY"

# Each discovered set's status, fetch time, digest and tags in the current snapshot
curl --fail "$BASE/discovered" -H "Authorization: Bearer $SQLBUILD_API_KEY"
```

- `wait` holds a response open for at most 60 seconds. Reusing a `request_id` queues nothing new.
- A request made while another republish of the target waits for the location joins it, so a burst
  of requests compiles once. Its `request_id` reads back the shared republish's state with its own
  reason and caller, which also go to the audit log. While one republish runs, at most one more
  waits behind it.
- Republishing needs `location.republish`, which the operator, developer and admin roles have.
  Reading `discovered` needs `view`.
- A failed discover function doesn't fail the publish, as its set keeps its last good items. Check
  the set's `status` and `tags` in `discovered` to confirm a deploy.
- The audit log records who asked and why, and the location prints both.
- A run keeps the snapshot it was queued on. A location whose run processes run without an image keeps
  snapshot copies in `.sqlbuild/snapshots/` (excluding env files) for
  [`snapshot_files_days`](../concepts/orchestration/server.md#set-retention) so queued runs and
  retries build their pinned snapshot.
- A location that [`sqb dev`](dev.md#republish-from-a-script) serves takes the same
  request at its UI address, with any `SQLBUILD_API_KEY`, as it has no sign-in.

### Republish without credentials

A server can let deploy scripts republish, read the request's status and read the discovered sets
without an API key or `sqb login` session, over HTTP or HTTPS. Set it in the server's `server.toml`:

```toml
[server]
allow_anonymous_republish = true

# Optional: each listed location's own answer, overriding the setting above
[server.anonymous_republish_locations]
"0193f3a4-7c1e-7b2a-9d4e-5f6a7b8c9d0e" = false
```

- Only the server's `server.toml` sets either key, so projects and locations can't open themselves.
  Every other route and UI action keeps its sign-in and permissions.
- A request with a key, a session, a cookie or a trusted proxy's username header is checked as
  usual, and a bad one is refused.
- A request without credentials must address the server by its browser sign-in origin's host, a
  trusted proxy's allowed host or an IP address, and a browser `Origin` must name the same server. Any
  other request is refused as unsigned, so a web page can't reach the server under its own domain
  name. A server without browser sign-in takes these requests at an IP address only.
- A reverse proxy in front of the server must pass the browser's `Host` through, as nginx does with
  `proxy_set_header Host $host`. One that rewrites it to the server's address lets any web page read
  the open locations' republish status and discovered sets.
- The audit log and the location record each request's reason and the caller's address as
  `anonymous from <address>`.
