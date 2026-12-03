<!-- generated-by: sqlbuild skills -->

# Scope Explorer

> Inspect visibility, explain resolution, browse declarations, and preview moves offline.

Online: https://sqlbuild.com/docs/concepts/declaration-scopes/explorer/

## Contents

- See available and used declarations
- Follow composed dependencies
- Explain a declaration or check placement
- Inspect test and scenario grants
- Preview a move or prospective path
- Browse large projects and automate

Scope Explorer (`sqb scope`) inspects declaration visibility, placement, and move impact offline
without connecting to a warehouse or modifying files. See the
[`sqb scope` CLI reference](../../cli/scope.md) for all flags, filters, and JSON fields.

## See available and used declarations

Pass a resource identity or path to see what it uses, its scope chain, and what else is visible:

```console
$ sqb scope model:orders
Scope
  Target: model:orders
  Path: sql/models/commerce/orders.sql

Used (2)
  ├─ ● constant:minimum_order_value  sql/models/commerce/constants/limits.sql:1
  └─ ● macro:formatted_order_total  sql/models/commerce/macros/python/orders.py:4

Scope chain
  ├─ exact-owner-private sql/models/commerce (3)
  ├─ descendant-public models (0)
  └─ project global (2)

Available (3 of 5, 2 collapsed)
  ├─ ● constant:minimum_order_value  sql/models/commerce/constants/limits.sql:1
  ├─ ○ enum:order_status  sql/models/commerce/enums/status.sql:1
  └─ ● macro:formatted_order_total  sql/models/commerce/macros/python/orders.py:4
  … 2 globals collapsed; run sqb scope model:orders --globals all
```

`●` marks declarations used by this resource; `○` marks unused visible declarations. Unused
project-wide globals stay collapsed by default unless you pass `--globals all`. Add `--verbose`
for full scope labels (`project`, `descendant-public`, `exact-owner-private`, `inherited_ancestor`).

## Follow composed dependencies

`Used` shows direct usages by default. Pass `--dependency-depth <n>` to follow transitive macro
calls:

```console
$ sqb scope model:orders --used-only --dependency-depth 1
Used (4)
  ├─ ● constant:minimum_order_value  sql/models/commerce/constants/limits.sql:1
  ├─ ● macro:add_tax  sql/macros/python/currency.py:1
  ├─ ● macro:formatted_order_total  sql/models/commerce/macros/python/orders.py:4
  └─ ● macro:round_money  sql/macros/python/currency.py:5
```

## Explain a declaration or check placement

Use `--explain <declaration>` to inspect consumers, dependencies, and required placement—and to see
why a declaration in a sibling branch is inaccessible (`sibling_scope`):

```console
$ sqb scope model:orders --explain macro:formatted_order_total
Explanation
  └─ ● macro:formatted_order_total  [macro; descendant-public; inherited_ancestor; params 1]
     Owning path: sql/models/commerce
     Consumers: model:orders
     Dependencies: macro:add_tax, macro:round_money
     Required scope: exact-owner-private
     Required path: sql/models/commerce

Diagnostics (1)
  ERROR S008 sql/models/commerce/macros/python/orders.py: Declaration 'macro:formatted_order_total' is currently descendant-public ... Move it to 'sql/models/commerce/_sqlbuild/_macros/'
```

Add `--include-nearby` to list declarations that exist in nearby sibling folders but are not
visible from the target resource.

## Inspect test and scenario grants

For unit tests and scenarios, `Relationship grants` lists declarations exposed through expected
models (`expected_model`) or macro-mode tests (`tested_macro`):

```console
$ sqb scope test:orders__completed_only --used-only
Used (1)
  └─ ● enum:order_status  sql/models/commerce/enums/status.sql:1

Relationship grants (1 of 1)
  └─ ● enum:order_status  sql/models/commerce/enums/status.sql:1
```

## Preview a move or prospective path

Use `--as-path` to check which declarations a resource would gain, lose, or break before moving it:

```console
$ sqb scope model:orders --as-path sql/models/finance/orders.sql
Move preview
  Resource: model:orders
  Destination: sql/models/finance/orders.sql
  Retained (2)
    ├─ ○ macro:add_tax  sql/macros/python/currency.py:1
    └─ ○ macro:round_money  sql/macros/python/currency.py:5
  Gained (2)
    ├─ ○ enum:finance_status  sql/models/finance/enums/status.sql:1
    └─ ○ macro:calculate_margin  sql/models/finance/macros/python/margin.py:4
  Lost (3)
    ├─ ● constant:minimum_order_value  sql/models/commerce/constants/limits.sql:1
    ├─ ○ enum:order_status  sql/models/commerce/enums/status.sql:1
    └─ ● macro:formatted_order_total  sql/models/commerce/macros/python/orders.py:4
  Invalidated usages (2)
    - constant:minimum_order_value
    - macro:formatted_order_total
```

Use `--at <path>` to inspect static visibility for a file that does not exist yet (reported with
`Completeness: partial` because runtime usages do not exist yet).

## Browse large projects and automate

In large projects, summarize folders with `--browse global` and drill down with
`--list global/constants` (combining kind, glob, or path filters). Pass `--json` for versioned,
machine-readable output suitable for editor tooling; constant values and secrets are never emitted.

    Review the directory rules behind the report.
    See all selectors, filters, pagination options, output sections, and JSON behavior.
