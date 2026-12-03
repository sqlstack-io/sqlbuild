<!-- generated-by: sqlbuild skills -->

# Providers

> Shared runtime services for Python nodes and hooks.

Online: https://sqlbuild.com/docs/concepts/python-nodes/providers/

## Contents

- Defining a provider
- Using providers
- Lifecycle
- Secrets
- Project layout

Providers are shared runtime services (API clients, external connections, validated configuration)
that SQLBuild discovers under `python/providers/` and injects into Python nodes, hooks, event
sinks, sensors, and calendars.

## Defining a provider

Create `provider.py` inside a capability folder under `python/providers/` and subclass `Provider`
from `sqlbuild.providers` (which extends
[pydantic-settings `BaseSettings`](https://docs.pydantic.dev/latest/concepts/pydantic_settings/)):

```python
# python/providers/warehouse_client/provider.py
from pydantic import SecretStr
from sqlbuild.providers import Provider

class WarehouseClient(Provider):
    """Client for the reporting warehouse."""

    api_key: SecretStr
    endpoint: str = "https://api.example.com"

    def setup(self, ctx):
        self.session = create_session(self.api_key.get_secret_value(), self.endpoint)

    def teardown(self):
        self.session.close()
```

- A class docstring is required (`P010`).
- Runtime name defaults to `lower_snake_case` of the class name (`WarehouseClient` ->
  `warehouse_client`); override with `provider_name = "..."`. Names share the project-wide resource
  namespace.
- Files named `__init__.py` or starting with `_` are skipped.

## Using providers

Inject providers into `@loader`, `@asset`, `@check`, or `@hook` functions by parameter name
(optionally type-annotated for compile-time validation), or access them dynamically via
`ctx.providers.<name>`:

```python
from sqlbuild.assets import asset
from python.providers.warehouse_client.provider import WarehouseClient

@asset
def export_orders(ctx, warehouse_client: WarehouseClient):
    """Export orders."""
    warehouse_client.session.upload(ctx.query("SELECT * FROM orders"))
```

## Lifecycle

1. **Discovery (compile time):** Discovers concrete `Provider` subclasses and validates settings
   from environment variables and `.env`.
2. **Lazy setup:** Calls `setup(ctx)` once on first access during a command. Unused providers are
   never set up.
3. **Teardown:** Calls `teardown()` in reverse setup order after the command finishes, even on
   failure (skipped only if a cancelled parallel discovered step is still running after 5s; see
   [Running items in parallel](discovered-nodes.md#running-items-in-parallel)).

Both `setup` and `teardown` are optional. `setup(ctx)` receives `ctx.target_config`
([Target settings](overview.md#target-settings)) for commands and sensors
that resolve a target, or `None` for targetless commands (`sqb format`) and calendars—guard for
`None` in providers shared with those.

## Secrets

Fields without defaults read from uppercase environment variables (`api_key` -> `API_KEY`) or the
project's [env file](../project-configuration.md#env-file). Every required field is
treated as a **secret** (annotate with `SecretStr` so values are never printed). Do not declare a
required secret as `None` and fail lazily inside `setup()`: SQLBuild checks required fields before
connecting to the warehouse.

| Command | When a required secret is unset |
| --- | --- |
| `compile`, `rules run`, `format`, `dag`, `lineage`, `scope` | Fails with `D012` unless [allowed](#allowing-missing-secrets) |
| `build`, `load`, `check` | Fails with `D012` before connecting if any selected node or sink uses the provider |
| `sqb plan` | Plans normally and lists blocked nodes ([Plans and runs](#plans-and-runs)) |
| Server runs | Nodes using the provider fail with `D012` before connecting; readers are skipped |
| `sqb debug` | Reports missing secrets as `WARN` |
| `sqb location health` | Reports `missing_secrets` (exit `1`) unless allowed by the target |

### Allowing missing secrets

Allow expected missing secrets for offline/static commands (execution commands still require them):

| Scope | Where | Setting |
| --- | --- | --- |
| Any provider on this machine | CLI / Env / `sqlbuild_local.toml` | `--allow-missing-secrets`, `SQLBUILD_ALLOW_MISSING_SECRETS=1`, or `[settings] allow_missing_secrets = true` |
| Specific providers on one target | `sqlbuild_project.toml` | `[targets.<name>] allow_missing_secrets = ["export_bucket"]` ([config](../project-configuration.md#allowed-missing-secrets)) |

On a location, target-allowed missing secrets appear as a note rather than a health problem.

### Plans and runs

- `sqb plan` prints a **Can't run** section (and `cant_run` in `--json`) naming missing variables,
  affected nodes, and their readers; the UI offers **Plan without these nodes**.
- A missing secret on an [event sink](../observability/event-sinks.md) provider blocks
  every run because sinks attach to all commands.
- `sqb plan` also lists used providers (`--verbose` lists consumer nodes), and the server UI's
  **Providers** page shows each provider's settings metadata and consumers without ever publishing
  values or defaults.

## Project layout

Give each provider its own capability folder under `python/providers/`:

```text
python/providers/
  warehouse_client/
    provider.py      # Provider subclass
    constants.py
    _helpers/        # private helpers
  slack_notifier/
    provider.py
```

Top-level `.py` files directly in `python/providers/` are discovered but flagged by
[Python Rules](../rules/python-rules.md#laying-out-providers).
