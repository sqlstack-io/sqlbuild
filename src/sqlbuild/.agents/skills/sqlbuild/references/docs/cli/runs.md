<!-- generated-by: sqlbuild skills -->

# sqb runs and logs

> Find a server run, see what failed, and read or follow its output from the terminal.

Online: https://sqlbuild.com/docs/cli/runs/

## Contents

- Find a run
- Show one run
- Read and follow output
- Credentials
- Options
- Exit codes
- Details

List a location target's runs on the control server, show one, and read its output. Inside a
project whose `[control]` names its `server` and `location`, the commands read the project's
default target there:

```bash
sqb runs --status failed
sqb runs show 0193f3a4-7c1e-7b2a-9d4e-5f6a7b8c9d0e
sqb logs 0193f3a4-7c1e-7b2a-9d4e-5f6a7b8c9d0e --tail 100
```

Anywhere else, name them:

```bash
sqb runs --server https://control.example.com --location-id $LOCATION --target production --status failed
```

Both commands read from the control server only. They open no project, warehouse connection,
Recall store or output store, and work whether Recall is on or off.

## Find a run

```bash
sqb runs --target production --job orders_job
```

```text
RUN ID                                STATUS        JOB                           QUEUED (UTC)         TOOK
0193f3a4-7c1e-7b2a-9d4e-5f6a7b8c9d0e  failed        orders_job                    2026-12-16 02:00:04  3m 12s
0193f2b1-4d0a-7c33-8e21-1a2b3c4d5e6f  success       orders_job                    2026-12-15 02:00:03  2m 58s
```

Runs are listed newest first. `--status` and `--job` filter them; `--job` takes a job or job group
key. `--limit` sets how many to list, 20 by default and at most 1,000. With a filter, the command
reads up to the newest 1,000 runs to find matches.

## Show one run

`sqb runs show RUN_ID` prints the run's status, times and reason, its related runs (its group run,
member runs and reruns), a group's root failures, and each failed node, with the error text of the
first 10. It ends with the `sqb logs` command for the run's first failed node.

Error text needs `view.evidence`. Without it, the nodes are still listed and the command says the
error text was withheld.

## Read and follow output

```bash
sqb logs RUN_ID --server https://control.example.com --location-id $LOCATION --target production --node model:orders --follow
```

`sqb logs` prints the run's last lines, 200 by default, in the order they were printed. `--node`
and `--stream` narrow them to one node or stream. `--follow` keeps printing new lines until the run
ends, then exits once its last lines are printed. Ctrl-C stops the command, not the run.

Reading output needs `view.evidence` on every node the run selected. Secrets are redacted as they
are in the UI.

## Credentials

Each command reads as the first of these that applies:

1. A service account key in `SQLBUILD_API_KEY`, for scripts and agents.
2. The saved [`sqb login`](login.md) session for `--server`.
3. No credentials, where the server allows it (see below).

The server applies the reader's permissions: listing and showing need `view` on the target, and
output and error text need `view.evidence`.

### Read runs without credentials

A server can let anyone who reaches it list runs, show them and, optionally, read their output.
Set it in the server's `server.toml`:

```toml
[server.anonymous_run_reads]
enabled = true
permissions = ["view.runs", "view.evidence"]
```

| Permission | What a request without credentials can read |
| --- | --- |
| `view.runs` | Run lists, run details, nodes and root failures. Required when `enabled` is `true`. |
| `view.evidence` | Also run output and node error text. Without it, these reads need credentials |

- The setting is off by default, and only the server's `server.toml` sets it.
- It opens these reads only. Every other route and UI action keeps its sign-in and permissions.
- A request with a key, a session, a cookie or a trusted proxy's username header is checked as
  usual, and a bad one is refused.
- A request without credentials must address the server as
  [republish without credentials](location.md#republish-without-credentials) requires.
- A request without credentials sees what a viewer sees in a run's details, including the names
  of the people who requested or cancelled it, its trigger's name, its Git revision and its image.
- Audit records of these reads and refusals name the actor `anonymous from <address>`.

## Options

| Option | Commands | Purpose |
| --- | --- | --- |
| `--server ORIGIN` | both | Server origin; HTTPS for a `sqb login` session. Default: `SQLBUILD_CONTROL_SERVER`, then `[control] server` |
| `--location-id UUID` | both | Location. Default: `SQLBUILD_CONTROL_LOCATION`, then `[control] location` |
| `--target TARGET` | both | Published target. Default: the project's `default_target` |
| `--ca-cert PEM` | both | Trust an additional CA certificate; applies only to a `sqb login` session |
| `--json` | both | `runs` writes one JSON document; `logs` writes one JSON object per line |
| `--status STATUS` | `runs` | Only runs with this status, such as `failed` or `running` |
| `--job KEY` | `runs` | Only runs of this job or job group |
| `--limit N` | `runs` | Most runs to list (default 20, at most 1,000) |
| `--node KEY` | `logs` | Only this node's output, such as `model:orders` |
| `--stream STREAM` | `logs` | `stdout` or `stderr` |
| `--tail N` | `logs` | Last lines to print (default 200, at most 2,000) |
| `--follow`, `-f` | `logs` | Print new lines until the run ends |

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Read; an empty list is a success and prints `No runs match.` |
| `1` | The server refused or failed the read, or could not be reached; the reason is on stderr |
| `2` | The command was used wrongly, such as a run ID that isn't a full UUID |

## Details

- Run IDs must be given in full. Copy them from `sqb runs` or the UI.
- `sqb recall` reads your project's own history of past invocations; these commands read the runs
  the server scheduled and ran.
