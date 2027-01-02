<!-- generated-by: sqlbuild skills -->

# sqb login and logout

> Authorize a bounded CLI session through your server's browser sign-in.

Online: https://sqlbuild.com/docs/cli/login/

Sign in to a SQLBuild server using its configured password, SSO or organization authentication:

```bash
sqb login --server https://control.example.com
```

Only authorize a request you started yourself. Compare the browser's verification code with
your terminal, sign in, and choose **Authorize CLI**. Return to the terminal for the completion
message. Choose **Cancel** to refuse the request.

The browser confirmation expires after five minutes and can be exchanged once. The CLI receives
its own bounded person session, not your browser cookie or a personal API token. Your existing
permissions still apply; signing in does not create a person, assign a role or grant access.

## Use a browser on another device

```bash
sqb login --server https://control.example.com --no-browser
```

Open the printed URL in your browser and compare its verification code with the terminal.
Keep the terminal running until it confirms completion. If the request expires or is cancelled,
start `sqb login` again.

## Sign in to a plain-HTTP server

A server on a private network can take `sqb login` over plain HTTP when both sides allow it. The
server sets `allow_http_login` in its [`server.toml`](../concepts/orchestration/server.md):

```toml
[server]
allow_http_login = true
```

Each command that signs in then needs your consent too. Inside a project, set it once on the
target, and `--allow-http-login` doesn't change it:

```toml
[targets.production.control]
allow_http_login = true
```

Outside a project, pass `--allow-http-login` to `sqb login`, `sqb logout`, `sqb runs`, `sqb logs`,
`sqb control`, `sqb sensor` and `sqb location`:

```bash
sqb runs --server http://control.internal.example.com:8000 --allow-http-login \
  --location-id "$LOCATION_ID" --target production
```

Run selectors with `--server` on `plan`, `build`, `test`, `check` and `audit`, and the warehouse
sync a signed-in `sqb build` asks for, always read the target's setting. Commands given
`--target` use that target's setting.

Every command that signs in over plain HTTP prints a warning, because anyone who can read the
network traffic can read the session. An HTTP session ends after 15 idle minutes instead of 60,
unless the server sets `cli_session_minutes`.

| Refusal | Fix |
| --- | --- |
| `plain-HTTP sign-in requires allow_http_login = true in [targets.<name>.control]; outside a project it requires --allow-http-login` | Inside a project, set it on the target; outside one, pass `--allow-http-login` |
| `this server does not allow plain-HTTP sign-in` | Set `allow_http_login = true` under `[server]`, or serve over HTTPS |

## Check your saved session

```bash
sqb login status --server https://control.example.com
```

This command verifies the saved session with the live server and prints only your person and
session identity as JSON. Disabled people, revoked sessions and password changes are enforced
by the server. If the session is unavailable, sign in again.

## Sign out

```bash
sqb logout --server https://control.example.com
```

Logout revokes the current CLI session and removes its local credential. It does not sign your
browser out. If the server cannot be reached, local cleanup still runs and the command reports
that remote revocation could not be confirmed.

Credentials use your OS credential store. On headless Linux without a desktop session, an
unavailable credential service permits a private fallback under
`~/.config/sqlbuild/credentials`, restricted to your user. A locked or ambiguous OS credential
store is an error: unlock it and retry. Credentials are never printed or written into a project.

| Option | Purpose |
| --- | --- |
| `--server ORIGIN` | Server origin, without a path, query or embedded credentials; `https://`, or `http://` with `--allow-http-login`. `sqb login` defaults to `SQLBUILD_CONTROL_SERVER`, then the project's `[control] server` |
| `--target TARGET` | `sqb login`: the project target whose `[targets.<name>.control] allow_http_login` applies (default: the project's `default_target`) |
| `--ca-cert PEM` | Trust an additional CA certificate for this server; certificate and hostname verification remain enabled |
| `--allow-http-login` | Outside a project, sign in over plain HTTP when the server also allows it |
| `--no-browser` | Print the confirmation URL without opening a browser; applies to sign-in |

Lifecycle messages go to stderr. Successful login and logout leave stdout empty; status writes
identity JSON to stdout. A failure exits nonzero and never prints a credential.
