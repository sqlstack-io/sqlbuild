<!-- generated-by: sqlbuild skills -->

# sqb scope

> Inspect declaration visibility, usage, placement, and move impact offline.

Online: https://sqlbuild.com/docs/cli/scope/

`sqb scope` inspects declaration visibility, actual usage, required placement, and move impact for
SQLBuild macros, enums, and constants—read-only and offline, without connecting to a warehouse.
See [Scope Explorer](../concepts/declaration-scopes/explorer.md) for workflow examples and
[Declaration Scopes](../concepts/declaration-scopes.md) for folder rules.

## Usage

```bash
sqb scope TARGET [flags]                  # inspect a resource, declaration, or path
sqb scope --at PATH [flags]               # inspect a prospective file or directory
sqb scope TARGET --as-path PATH [flags]   # preview moving an existing resource
```

`TARGET` accepts bare resource names (`stg_orders`), qualified identities (`model:stg_orders`,
`test:...`, `scenario:...`, `hook:...`, `function:...`, `audit:...`, `source:...`,
`macro:...`, `enum:...`, `constant:...`), model-private identities
(`enum:model:stg_orders._state`), or project-relative file paths. Macros, enums, constants, tests,
and audits always require their kind prefix (`C960` if omitted).

## Flags

| Flag | Description |
| --- | --- |
| `--at PATH` | Inspect static visibility at a prospective project-relative file or directory (trailing `/`) |
| `--as-path PATH` | Preview retained, gained, lost, and invalidated declarations if `TARGET` moved to `PATH` |
| `--browse PATH` | Show direct child declaration folders and recursive counts without listing items |
| `--list PATH` | Recursively list declarations under one declaration folder (for example `global/macros/finance`) |
| `--defined-under PATH` | Filter to declarations defined under `PATH` |
| `--kind macro\|enum\|constant` | Filter by declaration kind (repeatable) |
| `--match GLOB` | Case-sensitive glob filter on names or qualified identities |
| `--used-only` | Show only declarations consumed by the target |
| `--include-nearby`, `--nearby-depth N` | Show unavailable nearby declarations within `N` directory hops (default `1`) |
| `--dependency-depth N` | Follow transitive declaration calls from `Used` by `N` hops (default `0`) |
| `--explain QUALIFIED_NAME` | Show definition, visibility reason, consumers, dependencies, and required placement |
| `--globals summary\|used\|all` | Control global declarations in output (default `summary`: shows used globals, collapses unused) |
| `--page-size N`, `--after CURSOR` | Paginate lists using qualified identity cursors (default `100`) |
| `--paths relative\|compact\|none` | Control path rendering |
| `--allow-missing-secrets` | Run without provider secrets ([Secrets](../concepts/python-nodes/providers.md#secrets)) |
| `--verbose`, `-v` | Show full scope metadata columns and empty optional sections |
| `--json` | Emit versioned canonical JSON (currently `schema_version: 2`, deterministic ASCII, no ANSI) |

Filter order: `--defined-under` -> `--kind` -> `--match` -> `--used-only` -> `--dependency-depth`.

## Report sections

- **Used:** Declarations directly consumed by the target (plus transitive calls with
  `--dependency-depth`).
- **Scope chain:** Owner folder, ancestor folders, and project globals with declaration counts.
- **Available:** Declarations visible through the target's directory path (`●` used, `○` unused).
- **Relationship grants:** Declarations exposed to tests/scenarios via `__expected__<model>` or
  macro-mode `__macro_actual__` (never includes `MODEL()`-private declarations).
- **Nearby unavailable:** Opt-in (`--include-nearby`) declarations in sibling/nearby folders.
- **Move preview / Explanation:** Shown with `--as-path` or `--explain`.

Empty optional sections are omitted unless `--verbose` is set.

## Browsing, pagination, and safety

- **Large projects:** Start with `--browse .` or `--browse global` to see folder counts without
  dumping thousands of declarations, then drill down with `--list <folder> --page-size 50` and
  continue with `--after <next_cursor>`.
- **Partial projects:** Prospective paths (`--at`) and broken projects still return available static
  visibility marked `Completeness: partial` and exit non-zero.
- **Output safety:** Constant values, enum member values, macro bodies, credentials, and absolute
  host paths are never printed.
- **Scope:** Covers SQLBuild declarations only (not dbt models/macros under `sqb dbt`).

## Examples

```bash
sqb scope model:stg_orders --globals all
sqb scope model:stg_orders --used-only --dependency-depth 2
sqb scope model:stg_orders --explain enum:customer_status
sqb scope model:stg_orders --as-path sql/models/marts/orders/stg_orders.sql
sqb scope --at sql/models/staging/orders/new_model.sql
sqb scope model:stg_orders --browse global
sqb scope model:stg_orders --list global/macros/legacy --page-size 50 --json
```
