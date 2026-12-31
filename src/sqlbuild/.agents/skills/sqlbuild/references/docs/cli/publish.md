<!-- generated-by: sqlbuild skills -->

# sqb publish

> Deploy the current checkout as a target's default snapshot.

Online: https://sqlbuild.com/docs/cli/publish/

Run `sqb publish` in the project root to deploy the current checkout. The command waits for the
location to compile it and prints the published generation.

```bash
sqb publish --target prod --server https://control.example.com --location-id orders
```

Configure checkout uploads and start [`sqb location serve`](location.md) for that target.
Include `sqlbuild_project.toml`, `pyproject.toml` and `uv.lock` in the checkout. Install `uv` on the
location and workers.

## Configure checkout uploads

Give the target an `artifact_store` in the server's
[`server.toml`](../concepts/orchestration/server.md). The server writes checkouts there and the
location and workers read them. For a shared folder, mount it at the same path on all three.

```toml
[targets.prod]
artifact_store = "file:///srv/sqlbuild/checkouts"
```

Restart the server and `sqb location serve` after changing this setting. The current snapshot
stays live until the first successful upload. A restart or a file edit never publishes the folder
on an upload target.

| Target setting | How to publish |
| --- | --- |
| `artifact_store` set | Run `sqb publish --target prod` from the checkout. The server refuses `sqb location publish`. |
| `artifact_store` absent | Let `sqb location serve` watch the folder or run `sqb location publish` there. The server refuses uploads. |

Review the checkout and approve the publication in your browser. Approval requires
[`snapshot.publish`](../concepts/orchestration/server-access.md) on the target you publish to.
Only Admin has it by default. To let developers publish to a development target, assign them a
[project role that grants it there](../concepts/orchestration/server-access.md#let-developers-publish-to-a-development-target).

For CI, set `SQLBUILD_API_KEY` to a
[publish-only key](../concepts/orchestration/server-access.md#service-accounts) created for the
location and target, and specify `--server` or `SQLBUILD_CONTROL_SERVER` explicitly. The server
refuses the key on any other target. Remote uploads with a key require HTTPS.

| Option | Meaning |
| --- | --- |
| `--target NAME` | Target to deploy. Defaults to the project's `default_target`. |
| `--server URL` | Server origin. Overrides `SQLBUILD_CONTROL_SERVER` and the target or project `control.server`. |
| `--location-id NAME_OR_UUID` | Registered location. Overrides `SQLBUILD_CONTROL_LOCATION` and the target or project `control.location`. |
| `--project-dir PATH` | Checkout root. Defaults to the current directory. |
| `--snapshot default` | Only `default` is available. SQLBuild refuses other names. |
| `--no-browser` | Print the approval link without opening a browser. |
| `--allow-http-login` | Does not override project settings. For [plain HTTP sign-in](login.md), set `allow_http_login = true` on the server and in `[targets.<name>.control]`. |

The checkout includes uncommitted changes. SQLBuild respects `.gitignore` and excludes `.env`,
configured environment files and `sqlbuild_local.toml`. Keep other secrets outside the checkout.
An unchanged checkout skips the upload. If compilation fails, the command prints the error and
exits nonzero. The last successful snapshot stays live.
