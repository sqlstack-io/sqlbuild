<!-- generated-by: sqlbuild skills -->

# How Visibility Works

> See which enums, constants, and macros are available to each SQL file.

Online: https://sqlbuild.com/docs/concepts/declaration-scopes/visibility/

A file can use declarations available to the whole project, declarations in unprefixed roles under
`_sqlbuild/` folders owned beside or above it, and declarations in underscored roles owned directly
beside it.

## Start from the SQL file

SQLBuild starts from the file's **owner folder** (the directory directly containing it) and walks
up its resource tree:

```text
sql/models/
├── constants/warehouse.sql            available throughout sql/models/
└── commerce/
    ├── _sqlbuild/
    │   ├── enums/order_status.sql     available throughout commerce/ and below
    │   └── _constants/min_value.sql   available directly in commerce/ only
    ├── orders.sql                     sees warehouse, order_status, min_value
    └── history/
        └── archived_orders.sql        sees warehouse, order_status
```

## Supported resource trees

Scoped `_sqlbuild/` directories can live below these roots:

- `sql/models/` (models, inline hooks, and scoped audits, schemas, and hooks)
- `tests/unit/` (unit tests)
- `tests/scenarios/` (scenarios)
- `sql/functions/sql/` (SQL functions)
- `sql/sources/` (inline source expressions)

Top-level `sql/audits/`, `sql/schemas/`, and `sql/hooks/` are declaration roles, not resource
trees, and cannot contain `_sqlbuild/`. Each root is an isolated tree—declarations under
`sql/models/` are not visible under `tests/`. Use top-level `sql/constants/`, `sql/enums/`, or
`sql/macros/` when a declaration is shared across resource trees.

`_sqlbuild/` accepts only the roles listed on the [overview](../declaration-scopes.md) and
must sit inside a concrete subfolder (not at the project root or `sql/models/_sqlbuild/`).

## Which file controls visibility?

| SQL being compiled | SQLBuild starts from |
| --- | --- |
| Model query or inline SQL hook | The model file |
| Unit test SQL | The test file, plus tested-resource relationships |
| Scenario SQL | The scenario file, plus expected-model enum/constant relationships |
| Named SQL hook, audit, or reusable schema | The owner folder of its role (or project root for top-level roles) |
| SQL function | The function file under `sql/functions/sql/` |
| Inline source expression | The source definition |

Because a named hook, audit, or reusable schema resolves declarations from its own owner folder,
its meaning never depends on which model calls it. Calling a declaration that is not visible from
the model's folder fails with `S006`.

## Tests and expected output

A test sees declarations from its own folder tree plus file-based macros, enums, and constants
available to any model for which it defines an `__expected__<model>` CTE (including
exact-owner-private declarations):

```sql
TEST();

WITH
__expected__orders AS (
  SELECT
    1 AS order_id,
    @py.normalize_order_status("'completed'") AS normalized_status,
    @enum("order_status").COMPLETED AS status
)
```

This does **not** expose `MODEL()`-private declarations, and mocked input CTEs do not grant
production scope. When a test expects multiple models, SQLBuild unions their eligible file-based
declarations. Scenarios receive expected-model enums and constants (not macros).

Macro-mode tests automatically see the tested macro inferred from `__macro_actual__` and
file-based declarations from that macro's owner folder. Tests may also keep private helper macros
under `tests/unit/<folder>/_sqlbuild/_macros/`, which stay unavailable to production code.

## Macros importing macros

A macro file can import another project macro only if that macro is visible from the importing
file's owner folder—broadly scoped macros cannot import narrower child or sibling macros. See
[Composition and Context](../macros/composition-and-context.md).

## Names do not shadow

Public names are unique per feature (macro, enum, constant)—moving a declaration into a narrower
folder restricts access rather than overriding another declaration. Separate features have separate
namespaces, so `@py.format_currency()`, `@const("format_currency")`, and
`@enum("format_currency").USD` can coexist.

  Choose the simplest directory that matches where a declaration is used.
