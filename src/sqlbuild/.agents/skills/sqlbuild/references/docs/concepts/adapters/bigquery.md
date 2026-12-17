<!-- generated-by: sqlbuild skills -->

# BigQuery

> BigQuery adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/bigquery/

The BigQuery adapter is in beta: builds, tests and plans work, but it has had less production use so far. Please [report issues](https://github.com/sqlstack-io/sqlbuild/issues).

BigQuery requires the optional `google-cloud-bigquery` dependency:

```bash
pip install 'sqlbuild[bigquery]'
# or
uv pip install 'sqlbuild[bigquery]'
```

## Connection config

```toml
adapter = "bigquery"
default_target = "dev"

[connections.gcp]
project = "my-gcp-project"
location = "europe-west2"

[targets.dev]
connection = "gcp"
database = "my-gcp-project"
schema = "analytics_dev"
```

| Field | Description |
|-------|-------------|
| `project` | GCP project ID (required) |
| `location` | BigQuery dataset location - a region (`europe-west2`, `us-east1`) or multi-region (`US`, `EU`) |
| `credentials_path` | Path to a service account JSON key file. |
| `service_account_key` | Service account JSON as a string. Do not combine it with `credentials_path`. |
| `impersonate_service_account` | Email of the service account that runs your queries. |

## Authentication

If you omit both key settings, SQLBuild uses Application Default Credentials (ADC) from `gcloud auth application-default login` or the environment's service account. Set `project` even if your credentials specify a project.

**Service account file:**

```toml
[connections.gcp]
project = "my-gcp-project"
credentials_path = "/path/to/service-account.json"
```

To read the JSON from an environment variable instead, set `service_account_key = "${ENV:BIGQUERY_KEY_JSON}"` in place of `credentials_path`.

To run as another service account, set `impersonate_service_account` to its email. Grant the source identity Service Account Token Creator on that account. The target needs permission to run jobs in `project` and access the data. If impersonation fails, SQLBuild does not fall back to the source identity.

## Typed constants

BigQuery renders typed constant arrays with bracket syntax, objects as native JSON expressions, and exact decimals as `NUMERIC` expressions. For example:

```sql
['GB', 'FR', 'HK']
JSON '{"GB":"Great Britain"}'
NUMERIC '2.4700'
```

BigQuery does not support arrays of arrays. A nested list or set requested with `render_as array` fails at compile time rather than producing invalid BigQuery SQL. Parenthesized `value_list` rendering remains available for ordinary scalar collections used with `IN`.

See [Collections and Rendering](../constants/collections-and-rendering.md#native-array-rendering) for declarations, rendering precedence, and the cross-adapter matrix.

## Functions in unit tests

BigQuery temporary functions exist only inside one script, so `sqb test` calls the built function.
Run `sqb build` before testing a new or changed function. See [Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test).
