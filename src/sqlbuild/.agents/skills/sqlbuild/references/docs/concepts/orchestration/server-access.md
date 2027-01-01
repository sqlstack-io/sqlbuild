<!-- generated-by: sqlbuild skills -->

# Server access

> Sign people in to the SQLBuild control server with passwords, a reverse proxy, or OIDC groups, give scripts service accounts, and define project roles.

Online: https://sqlbuild.com/docs/concepts/orchestration/server-access/

## Contents

- Passwords
- Reverse proxy (`[trusted_proxy]`)
- OIDC groups (beta)
- Service accounts
- Define project roles

People sign in to the control server's Web UI and API, scripts and CI pipelines use service
accounts, and project roles limit what each of them can do to which nodes. The settings below go in
`server.toml`; see [Server operations](server.md) for the rest of it.

Choose one human sign-in method (`password_origin`, `[oidc]`, or `[trusted_proxy]`); they cannot be
combined.

## Passwords

With `[server] password_origin` set, someone with `user.manage` adds users under **Settings → People
→ Add person** (minimum 12-character initial password; users can change it after signing in).

## Reverse proxy (`[trusted_proxy]`)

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
- `sqb login` requires an `https://` URL unless the server and the person both allow plain HTTP;
  see [Sign in to a plain-HTTP server](../../cli/login.md#sign-in-to-a-plain-http-server). Code
  locations and run processes use bearer tokens.
- On a plain-HTTP server, scripts can use a service account key in `SQLBUILD_API_KEY`, which
  prints a warning when the server is not on a loopback address. Deploy scripts can also
  republish with no credentials when the server sets `allow_anonymous_republish`; see
  [Republish without credentials](../../cli/location.md#republish-without-credentials).

## OIDC groups (beta)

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

## Service accounts

Use service accounts for scripts and CI pipelines (`Authorization: Bearer $SQB_SERVICE_KEY`). Keys
start with `sqbk_` and are shown only once on creation or rotation:

```bash
sqb admin create-service-account orders-deploy --role developer --description "Release pipeline"
```

| Command | Effect |
| --- | --- |
| `sqb admin create-service-account NAME --role publisher --location-id UUID --target prod` | Prints a key that can only [publish the default snapshot](../../cli/publish.md) for that location and target |
| `sqb admin create-service-account NAME --role ROLE` | Creates an account (`viewer`, `operator`, `developer`, or `admin`) and prints its key (or import one with `--key-from-env VAR`) |
| `sqb admin rotate-service-account NAME` | Issues a new key; optional `--overlap-minutes` (up to `1440`) keeps the previous key working |
| `sqb admin disable-service-account NAME` / `enable-service-account NAME` | Revokes or restores the account's keys |
| `sqb admin list-service-accounts` | Lists accounts, roles, and key prefixes |

Service accounts do not inherit `default_role`, cannot sign in to the browser or `sqb login`, and
log all actions in the security audit log.

## Define project roles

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
- Variable values in run history, on a job's page and on the Plan page show only to people with
  `view.sql` on every node of the publication. Everyone else sees variable names only, and so do
  run reads made with a location's installation token. A rerun still uses the values its run
  started with. The exception is the past-run read that `sqb` uses with `--server` to
  [start from a run's settings](../selectors.md#starting-from-the-runs-settings): it
  returns the run's variable values to anyone with `view`, so a local rerun can repeat them.
- `trigger.toggle` and `sensor.reset_cursor` require permission on every node the schedule's job
  writes (or every node of the target for sensors).
- `snapshot.publish` lets a person approve an uploaded checkout from [`sqb publish`](../../cli/publish.md)
  on the location and target the role is assigned for. Only Admin has it by default; see
  [Let developers publish to a development target](#let-developers-publish-to-a-development-target).
  `location.republish` lets a person republish the location's code without granting permission to
  upload a checkout.
- `data.preview` covers [previewing a model's rows](../../cli/preview.md#previewing-through-a-server)
  on a location and target. Developer and admin roles have it, because each preview uses warehouse
  time.
- Assign a project role via `POST /api/admin/roles` using the role key. Grants add up across roles.

### Let developers publish to a development target

Define a role that grants `snapshot.publish`, publish it with the project, then assign it on the
development target only:

```toml
[roles.development_publisher]
description = "Publish development checkouts"

[[roles.development_publisher.grants]]
nodes = ["sql/models"]
permissions = ["snapshot.publish"]
```

```json
{"principal_id": "PERSON_UUID", "role": "development_publisher", "location_id": "LOCATION_UUID", "target": "development"}
```

A person holding this role approves `sqb publish --target development`. Approving the same
checkout for `production` is refused with `missing snapshot.publish permission for this target`.

- The grant counts only when its selector matches at least one node in the target's current
  snapshot. The first publish to a new target needs an admin or a publisher key.
- CI can't approve a checkout. Give a pipeline a
  [publisher key](#service-accounts) created for one location and target; the server refuses it
  on any other target.
