# Run the reference Docker Compose stack

This Linux reference runs PostgreSQL, the native SQLBuild server/scheduler, and one outbound
Python code location. Run processes use Docker only. The server image contains no Python or project.
The location image includes the example orders project and its Python dependencies.

Use Docker Engine with a Unix socket and Docker Compose 2.23.1 or newer, or Podman 5 (see
[Run on Podman](#run-on-podman)), and `jq`. Docker socket access is host-administrator authority:
only the server gets that socket and control-store credentials.
Locations and run processes get warehouse access, but no control-store credentials or inbound ports.
The default server port binds to loopback, not the public network.

## Build the images

The images install a released SQLBuild from PyPI. Copy the example settings and set
`SQLBUILD_VERSION` in the ignored `.env` to the release you deploy:

```sh
cp deploy/compose.env.example .env
```

To test unreleased code from a trusted checkout instead, set `SQLBUILD_SOURCE=wheels` and build
matching wheels first, with Python 3.12, `uv` and a Rust toolchain:

```sh
uv sync --locked --all-extras
uv run --no-sync maturin build --release --compatibility linux --out dist
uv run --no-sync maturin build --manifest-path crates/sqlbuild-cli/Cargo.toml --release --compatibility linux --out dist
```

Keep only the matching SQLBuild and CLI wheels in `dist/`; their Python version and architecture
must match the image's `PYTHON_VERSION` build argument and Docker host.

Set the other `.env` values. Use a unique PostgreSQL password and put its URL-encoded value
in `SQLBUILD_CONTROL_DATABASE_URL`, for example
`postgresql://sqlbuild:<encoded-password>@postgres:5432/sqlbuild`.
Set `DOCKER_GID` to `stat -c %g /var/run/docker.sock` and `SQLBUILD_GIT_REVISION` to
`git rev-parse HEAD`. The default image uses Python 3.12. Do not put credentials in build
arguments or project files.
The Docker build context includes only wheels and the example project.

```sh
docker compose build
docker compose up -d --wait postgres
```

## Register and start the code location

Run these commands on the trusted control-store owner's host. They use the server image's
direct-store administration path, not an HTTP or person-role grant:

```sh
docker compose run --rm --no-deps server admin create-location orders
```

It prints `Registered location orders (<location_id>)`.

The server reads `/etc/sqlbuild/server.toml`, which `compose.yml` writes from its `server` config.
Its `[[sandbox_workers.docker]]` entry starts run processes for the location named `orders`, so create the
location before the server starts. Edit that config and recreate the server to change sandbox workers,
retention or sign-in; see `sqb server` in the documentation for every setting.

Replace `.env`'s placeholder `SQLBUILD_LOCATION_ID` with that ID. Issue a
bounded credential, using a future RFC 3339 expiry you choose:

```sh
SQLBUILD_LOCATION_TOKEN="$(docker compose run --rm --no-deps -T server admin issue-location-token "$SQLBUILD_LOCATION_ID" --expires-at "$EXPIRY")"
```

Shell variables above must be set explicitly; Compose's `.env` file is not sourced by the shell.
The command prints the one-time bearer alone on stdout and what it did on stderr; `-T` keeps the
two apart. Store it in `.env` as `SQLBUILD_LOCATION_TOKEN`, restrict the file to its owner
(`chmod 600 .env`), and start the stack:

```sh
docker compose up -d --wait server location
docker compose logs -f server location
```

The location watches and compiles its baked project, publishes a successful snapshot, and checks
its warehouse connection. The example schedule runs every minute. The server resolves the
running container's actual Docker image ID at publication; no `--image-id` or Docker socket is
needed in the location. Run processes recompile in that pinned image and verify environment and node
hashes before writing. The warehouse persists in its named volume, and so does run output: the
`output` volume is mounted at `/home/sqlbuild/.local/state/sqlbuild/output`, the server's default output
folder with PostgreSQL in this image, so recreating the server keeps it. `docker compose down
--volumes` deletes both.

Check the location the way a deploy's cutover check would; it exits 0 only when the newest instance
loaded the current code, 3 while it is still starting, and 1 when the location is down or its last
load failed. The container's own health check passes `--allow-starting`, so a starting location
counts as alive:

```sh
docker compose exec location sqb location health --server http://server:8000 --location-id "$SQLBUILD_LOCATION_ID" --target development
```

Run processes get the location container's memory, CPU and process limits (`cpus: 2` and
`mem_limit: 1g` in `compose.yml`), dropped capabilities and security options. Add a
`[sandbox_workers.docker.run]` table to the `server` config for different run process limits, and give a job
`resources` to ask for more or less, up to the table's `max_memory`.

For your project, build the `runtime` target as a base, then extend it with `COPY --chown=10001:10001`
of your project to `/project`, install its locked dependencies, and set `SQLBUILD_GIT_REVISION`.
Set `SQLBUILD_LOCATION_IMAGE` to that project image. Give location UID 10001 access to its
warehouse volumes. Never mount control credentials, location-token files, or Docker sockets
into the location: run processes inherit its mounts and filtered warehouse environment.

## Redeploy without interrupting a run

For an upload target, deploy from the checkout and wait for the location to compile it:

```sh
sqb publish --target prod --server https://control.example.com --location-id orders
```

Set `artifact_store` under `[targets.prod]` in `server.toml` and make the store readable by the
location and workers. The location installs each checkout's locked dependencies with `uv`, which
the `runtime` image includes; keep it in a project image built on `runtime`. See
[checkout uploads](https://sqlbuild.com/docs/cli/publish/) for the lockfile and approval
requirements. The location ignores folder edits on that target.

For a folder target, build the project into a revision-tagged image. Set `SQLBUILD_LOCATION_IMAGE` to that
image and update only the location:

```sh
docker compose up -d --no-deps location
```

Active run processes keep their existing image, process, mounts, and independent network endpoint.
They also keep running while the server restarts: a run process holds its run's results and output
until the server answers again, for up to `SQLBUILD_RUN_PROCESS_CONTROL_GRACE` (5 minutes by default,
at most 8), and the restarted server adopts it. A longer outage fails the run; see
[Run process outages and server restarts](https://sqlbuild.com/docs/concepts/orchestration/server/#run-process-outages-and-server-restarts).
New publications affect only new runs. A failed compile does not replace the last good snapshot;
its scheduled jobs still launch from the last good image even while the new location is broken.
Keep the warehouse mounts, network, working directory, and warehouse environment compatible with
that image. Changing those deployment settings requires a coordinated maintenance window.

Retain every image referenced by a published snapshot or run. Do not run indiscriminate image
pruning or delete those images. Inspect `sqb_snapshots.image_id` and `sqb_runs.image_id` through
the trusted control-store owner before implementing retention. Removing a required image makes
a queued or historical run unlaunchable.

For bind-mounted source development, explicitly add the development overlay:

```sh
docker compose -f compose.yml -f deploy/compose.dev.yml up -d
```

The location watcher republishes changed source. The overlay keeps `target` and `logs` in
named volumes owned by the image's runtime user, so location and run process output does not require
changing the host source tree's ownership. Use the same overlay for `down --volumes` when removing
these development caches and logs. Run processes reject source drift against a pinned snapshot; the
bind mount is not an immutable deployment and does not provide old-source fallback.

## Run on Podman

The stack runs on Podman 5 through its Docker-compatible API socket. Run processes start, report their
exit, share the location's volumes and network, and run the image ID the location published, as
they do on Docker.

For rootful Podman, start the system socket, `/run/podman/podman.sock`:

```sh
sudo systemctl enable --now podman.socket
```

The socket belongs to `root:root` with mode `0660`. Give it a dedicated group instead, so the
server joins that group rather than `root`:

```sh
sudo groupadd --system sqlbuild-socket
sudo systemctl edit podman.socket  # add the two lines below under [Socket]
# SocketGroup=sqlbuild-socket
# SocketMode=0660
sudo systemctl restart podman.socket
```

For rootless Podman, start your user's socket, `$XDG_RUNTIME_DIR/podman/podman.sock`, with
`systemctl --user enable --now podman.socket`. It belongs to your user, and containers run in your
user's namespace.

Install Docker Compose 2.23.1 or newer as a Docker CLI plugin; `podman compose` runs it against
the Podman socket. `podman-compose` cannot run this stack, because it does not create the
server's `server.toml` from `compose.yml`.

In `.env`, set `DOCKER_SOCKET` to the socket path and `DOCKER_GID` to
`stat -c %g "$DOCKER_SOCKET"`. Then run each `docker compose` command in this guide as
`podman compose`. Check that it uses Docker Compose: `podman compose version` prints
`Docker Compose version`.

## Run as Podman Quadlet units

Quadlet runs the server and a location as systemd services, without Compose. These rootful units
use the socket group set up in [Run on Podman](#run-on-podman) and images you built or pulled.

Name the location container in the server's sandbox worker, in `/etc/sqlbuild/server.toml`:

```toml
[server]
host = "0.0.0.0"
port = 8000

[[sandbox_workers.docker]]
location = "orders"
target = "development"
server_url = "http://sqlbuild-server:8000"
slots = 1
socket = "/var/run/docker.sock"
location_container = "orders-location"
executable = "/usr/local/bin/sqb"
```

Store the control database URL and, after `sqb admin create-location orders` and
`sqb admin issue-location-token`, the location's bearer as Podman secrets:

```sh
printf '%s' "$SQLBUILD_CONTROL_DATABASE_URL" | sudo podman secret create sqlbuild-control-database-url -
printf '%s' "$SQLBUILD_LOCATION_TOKEN" | sudo podman secret create sqlbuild-orders-location-token -
```

Put these three files in `/etc/containers/systemd/`. `/etc/containers/systemd/sqlbuild.network`:

```ini
[Network]
NetworkName=sqlbuild
```

`/etc/containers/systemd/sqlbuild-server.container`, with `GroupAdd` set to
`getent group sqlbuild-socket | cut -d: -f3`:

```ini
[Unit]
Description=SQLBuild server and scheduler
Requires=podman.socket
After=podman.socket network-online.target

[Container]
Image=localhost/sqlbuild-server:0.224.0
ContainerName=sqlbuild-server
Network=sqlbuild.network
PublishPort=127.0.0.1:8000:8000
Volume=/etc/sqlbuild/server.toml:/etc/sqlbuild/server.toml:ro
Volume=/run/podman/podman.sock:/var/run/docker.sock
Volume=sqlbuild-output:/home/sqlbuild/.local/state/sqlbuild/output
GroupAdd=993
SecurityLabelDisable=true
Secret=sqlbuild-control-database-url,type=env,target=SQLBUILD_CONTROL_DATABASE_URL
HealthCmd=curl --fail --silent --output /dev/null http://localhost:8000/api/openapi.json
HealthInterval=10s
HealthStartPeriod=30s

[Service]
Restart=always
TimeoutStartSec=120

[Install]
WantedBy=multi-user.target
```

`/etc/containers/systemd/orders-location.container`, with the `location_id` that
`create-location` printed:

```ini
[Unit]
Description=SQLBuild orders code location
Wants=sqlbuild-server.service
After=sqlbuild-server.service

[Container]
Image=localhost/sqlbuild-orders:0.224.0
ContainerName=orders-location
Network=sqlbuild.network
Volume=sqlbuild-warehouse:/warehouse
Secret=sqlbuild-orders-location-token,type=env,target=SQLBUILD_LOCATION_TOKEN
Exec=location serve --server http://sqlbuild-server:8000 --location-id 00000000-0000-0000-0000-000000000001 --target development
HealthCmd=sqb location health --allow-starting --server http://sqlbuild-server:8000 --location-id 00000000-0000-0000-0000-000000000001 --target development
HealthInterval=30s
HealthStartPeriod=60s
PodmanArgs=--cpus 2 --memory 1g

[Service]
Restart=always
TimeoutStartSec=120

[Install]
WantedBy=multi-user.target
```

Then load and start them:

```sh
sudo systemctl daemon-reload
sudo systemctl start orders-location.service
sudo podman healthcheck run orders-location
```

- `ContainerName=` must equal the sandbox worker's `location_container`: the server finds the location's
  image, mounts, network and limits through that container, and run processes join its network.
- Write the location ID literally in `Exec=` and `HealthCmd=`. systemd expands `${...}` in those
  lines from the service's environment, not the container's.
- `Restart=always` restarts either container when it exits. The location only `Wants=` the server,
  so a server restart leaves it running; it checks in again when the server is back.
- The server resolves sandbox worker locations when it starts. To add a location, create it, add its
  sandbox worker and container unit, then restart the server: `sudo systemctl restart sqlbuild-server`.
- The `sqlbuild-output` volume keeps run output when the server's container is recreated. Podman
  creates it on first use, owned by the image's user (10001).
- `SecurityLabelDisable=true` lets the server use the socket on SELinux hosts.

## Credentials, identity, and platform events

Rotate a location credential with `docker compose run --rm --no-deps -T server admin rotate-token
TOKEN_UUID`, store the one-time replacement bearer it prints on stdout, and recreate the location. The scope and
expiry stay unchanged, and the old credential is revoked atomically. Service-account principal
tokens are separate from location/run tokens. Person identities do not become machine bearers.

For OIDC sign-in, add an `[oidc]` section to the `server` config with `origin`, `issuer`,
`client_id`, and explicit `identities` subject-to-existing-person UUID bindings, and name the
client secret's environment variable in `client_secret_env`. Both origin and issuer require
HTTPS. Terminate HTTPS at a trusted proxy, preserve the external Host, restrict backend access,
and register `/api/auth/oidc/callback` at the issuer. The callback verifies an explicitly bound,
enabled person and issues a one-hour browser session. With a trusted proxy, every request
authenticates from the configured socket peer and the upstream-replaced `X-SQB-User` subject; no
browser session is issued, and mutations require the configured origin. Neither mechanism
provisions people or grants roles. A session bearer stays in a Secure, HttpOnly, host-only
cookie; mutations require the returned CSRF token and matching origin. Sessions work across replicas sharing the installation, with live
person and role checks. `POST /api/auth/logout` revokes the session across replicas; password
resets and `grant-admin` revoke all of that person's browser sessions.

The local control-store owner initializes the first installation administrator with
`sqb admin create-user NAME`, which prints the new person's ID, then provisions its password
separately with `sqb admin set-password PRINCIPAL_ID`. `create-user` works only while no person exists; once
anyone exists, use `grant-admin` instead. `create-principal` creates a role-free identity, not
another administrator. With password, OIDC or trusted-proxy authentication, installation administrators
use `POST /api/admin/people/{principal_id}` with a JSON action of `grant`, `revoke`, `disable`,
or `enable`, their session cookie and CSRF header. This cannot remove or disable the final active
administrator. These endpoints never authorize a machine bearer or grant non-admin defaults.

If administrator access is lost, run `sqb admin grant-admin PRINCIPAL_ID` as the installation's local
control-store owner; servers may keep running. It enables an existing person, grants installation
admin membership, revokes that person's browser sessions and records an audit event. It never
creates a person. Provision a password with `set-password` if needed.

An installation administrator assigns or revokes additive built-in roles through
`POST /api/admin/roles`, using `principal_id`, `role`, optional `location_id` and `target`,
and `revoke` (false for a grant). An administrator assignment must be installation-wide.
Other built-ins can be installation-wide or restricted to a location or target. Revocation
also works while a person is disabled, before they are enabled again.

Browser sessions use `GET /api/control/locations/{location_id}/targets/{target}/runs`
for recent run metadata, `POST /api/control/runs` for published-job requests, and
`POST /api/control/triggers` for trigger overrides. Use `POST /api/control/runs/cancel`
with `run_id`, `event_id` and `reason` to request cancellation; use
`POST /api/control/runs/rerun` with `run_id`, `source_run_id`, `from_failure`, `reason`
and `priority` to repeat a terminal run. Retrying an identical request is idempotent, but
still requires live permission. Reruns keep the original snapshot, image, selection and bounds;
`from_failure` narrows selection to durable failed/skipped outcomes. Cancellation of active
work remains a request until its run process confirms shutdown; it never releases ownership early.
Viewers can read metadata but cannot run, cancel or rerun jobs; operators and developers can
control ordinary jobs and toggle triggers. Ad-hoc reruns also require developer or admin access.
Full-refresh jobs, published cursor bounds, explicit backfill windows and their reruns require
an installation administrator in these endpoints. Sensitive work can still be cancelled without
history-rewrite permission. The server defaults to `--default-role none`: a person with no
assigned role cannot use them. Set `--default-role viewer` to give every authenticated person
installation-wide metadata access, including people whose explicit roles have been revoked.
This is a live server setting, not a persisted assignment; returning it to `none` removes that
ambient access without changing explicit grants. It never permits SQL, evidence, job execution
or administration. Metadata responses do not contain SQL, sampled rows or captured output.
These person routes do not accept machine
credentials; location and run process credentials continue to use the separate machine routes.

Set `SQLBUILD_PLATFORM_WEBHOOK_URL` in `.env` before creating the server to receive the native
platform stream. Leave it unset to disable delivery. Receivers must deduplicate by `event_id`
or the matching `Idempotency-Key` header: delivery is at least once and retries after failure.
The native watchdog runs independently of location Python and scheduler leadership. It observes
heartbeats, overdue ticks, missing leadership, and locations silent for over 90 seconds; its
30-second scan and delivery polling add detection latency. Each alert is sent once when its
condition starts, not on every scan. Monitor platform heartbeats from
outside this stack too: a stopped server cannot report its own outage.

## Back up and upgrade

Back up PostgreSQL with `pg_dump` using your normal protected database backup tooling. Back up
a SQLite control store with `sqlite3 <file> ".backup '<copy>'"` while the server runs, or stop the
server and copy the database file together with its `-wal` file; the database file alone can miss
recent commits. Also
back up warehouse data, the restricted `.env`, the `server` config, and referenced project
images. Keep backup credentials and output outside the repository. Test restoration before an
upgrade. Ordinary `docker compose down` preserves named volumes; `down --volumes` destroys them.

Upgrade matching server/location wheels and images together, retaining referenced old project
images. The native server applies additive control-store migrations before its API reports
ready. Do not start an older server against a newer schema without a documented compatible
rollback or restored backup. Scheduler leadership resumes from durable ticks after restart;
catch-up runs each trigger's latest missed time once, not every missed time.
The Docker sandbox worker adopts an existing claim-labeled run process rather than starting a duplicate.

## Verify the packaged lifecycle locally

`make test-compose` builds matching wheels and images, then tests scheduled Docker execution,
redeploy during an active run, failed-deploy fallback, scheduler catch-up, credential/mount
isolation, the development overlay's source reload and run process outputs, and the stopped-location
platform webhook against PostgreSQL. It also backs up the
populated control store, restores into an empty database, compares every public table's row count
and content digest before restarting writers, and checks that retained credentials and last-good
scheduling work after restore without duplicate ticks. This is a control-store restore check,
not an image, secret-file, or warehouse disaster-recovery test. It creates disposable containers
and volumes and removes them on exit. It needs Docker, Compose, and network access for image
and Python dependency downloads; it never deploys to an external installation.
