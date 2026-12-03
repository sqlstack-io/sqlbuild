<!-- generated-by: sqlbuild skills -->

# Declaration scopes

> Limit enums, constants, macros, audits, schemas, and named hooks to the parts of a project that use them.

Online: https://sqlbuild.com/docs/concepts/declaration-scopes/

Declarations placed in top-level directories (`sql/macros/`, `sql/constants/`, `sql/enums/`, etc.)
are available across the whole project. When a declaration is only used inside one folder or
folder tree, move it under that folder's `_sqlbuild/` directory—no TOML configuration required.

| Kind | Project-wide | Owner folder and below | Owner folder only |
| --- | --- | --- | --- |
| Macros (`.py` / `.sql`) | `sql/macros/python/`, `sql/macros/sql/` | `_sqlbuild/macros/python/`, `_sqlbuild/macros/sql/` | `_sqlbuild/_macros/python/`, `_sqlbuild/_macros/sql/` |
| Enums | `sql/enums/` | `_sqlbuild/enums/` | `_sqlbuild/_enums/` |
| Constants | `sql/constants/` | `_sqlbuild/constants/` | `_sqlbuild/_constants/` |
| Generic audits | `sql/audits/generic/` | `_sqlbuild/audits/generic/` | `_sqlbuild/_audits/generic/` |
| Singular audits | `sql/audits/singular/` | `_sqlbuild/audits/singular/` | Not supported |
| Reusable schemas | `sql/schemas/` | `_sqlbuild/schemas/` | `_sqlbuild/_schemas/` |
| Named SQL hooks | `sql/hooks/sql/` | `_sqlbuild/hooks/sql/` | `_sqlbuild/_hooks/sql/` |
| Python hooks (`.py`) | `sql/hooks/python/` | `_sqlbuild/hooks/python/` | `_sqlbuild/_hooks/python/` |

Single-model constants and enums can also live inside that model's `MODEL()` header
([Model-Private Values](model-private-values.md)). Functions (`sql/functions/`) stay
project-wide because they deploy as warehouse objects.

## Example

```text
sql/models/
├── constants/warehouse.sql         available throughout sql/models/
└── commerce/
    ├── _sqlbuild/
    │   ├── macros/currency.py      available throughout commerce/ and below
    │   └── _enums/grain.sql        available directly in commerce/ only
    ├── orders.sql                  sees warehouse, currency, and grain
    ├── finance/
    │   ├── _sqlbuild/macros/tax.py available throughout finance/
    │   └── revenue.sql             sees warehouse, currency, and tax
    └── fulfillment/
        └── shipments.sql           sees warehouse and currency
```

The folder containing `_sqlbuild/` is the **owner folder**. Unprefixed roles apply to the owner
and all descendants; underscored roles (`_macros`, `_enums`, etc.) apply directly to the owner
folder only. Declarations never flow upward or into sibling folders.

`_sqlbuild/` accepts only the role directories listed above and must sit below a concrete owner
directory (not at the project root or directly under `sql/models/_sqlbuild/`). A declaration file
resolves the macros, enums, and constants it references from its owner folder, not from the role
directory itself.

## Labels in `sqb scope` output

| Label | Meaning |
| --- | --- |
| `project` | Available throughout the project |
| `descendant-public` | Available in this folder and folders below it |
| `exact-owner-private` | Available directly in this folder only |
| `model-private` | Available to one model only |

## Placement rule

SQLBuild enforces tightest-owner placement: every declaration must live in the narrowest folder
that contains all of its consumers. A top-level declaration is valid only when its consumers span
unrelated folders or resource trees (such as models and tests).

    See which declarations a model, test, hook, or function can use.
    Choose the narrowest folder that contains every real use.
    Ask SQLBuild what a file can use and preview how moving it would change that answer.

See [Variables and placeholders](interpolation.md) for project, environment, and
runtime context values, which are separate from declarations.
