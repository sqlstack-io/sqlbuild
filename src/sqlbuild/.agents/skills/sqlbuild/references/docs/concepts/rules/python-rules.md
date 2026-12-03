<!-- generated-by: sqlbuild skills -->

# Python Rules

> Check the project's Python for annotations, imports, function shape and the layout of python/nodes/.

Online: https://sqlbuild.com/docs/concepts/rules/python-rules/

## Contents

- Selecting the Python Rules
- Laying out `python/nodes/`
- Writing nodes as units
- Laying out providers
- Laying out sensors and calendars
- Testing Python
- Keeping compile-time Python pure
- Rule families
- Rule options

The `SQBRPYTHON` Rules enforce layout, typing, purity, and test conventions across your project's
Python code. Select the family in `sqlbuild_project.toml` or preview it with `sqb rules run SQBRPYTHON`:

```toml
[rules]
select = ["SQBR", "SQBRPYTHON"]
```

## Selecting the Python Rules

`SQBR` alone does not enable `SQBRPYTHON`; select `SQBRPYTHON` or individual codes explicitly:

| Selection | Python Rules enabled |
| --- | --- |
| `select = ["SQBR"]` (or omitted) | None |
| `select = ["SQBRPYTHON"]` | All default-on Python Rules |
| `select = ["SQBRPYTHON", "SQBRPYTHON306"]` | Defaults plus opt-in `SQBRPYTHON306` |
| `select = ["SQBRPYTHON101"]` | `SQBRPYTHON101` only |

`SQBRPYTHON306` (unreachable definitions) and `SQBRPYTHON507` (parameter mutation in phase helpers)
are off by default and must be selected by exact code. `ignore = ["SQBR"]` disables them as usual.

Rules check every supported project Python folder
([Project layout](../project-configuration.md#project-layout)); `python/nodes/`-scoped
Rules check only runtime node packages, and `tests/`-scoped Rules check only Python tests.

## Laying out `python/nodes/`

`SQBRPYTHON001`–`SQBRPYTHON002` organize `python/nodes/` by business domain rather than node kind.
Directly under `python/nodes/`, keep only domain packages, `utils/` (cross-domain shared code),
and `__init__.py`—no root modules, kind folders (`loaders/`, `assets/`), or generic names
(`common`, `helpers`, `shared`, `lib`, `misc`, `base`, `util`, `utils` inside domains).

```text
python/nodes/
  __init__.py
  fulfillment/
    shipment_export/
      asset.py         # @asset declaration -> delegates to main()
      main.py          # main(), unit implementation
      checks.py        # @check declarations for this unit
      _helpers/        # private unit helpers
  utils/
    currency/format.py
```

## Writing nodes as units

`SQBRPYTHON003`–`SQBRPYTHON012` keep each node or factory in its own unit folder with a
kind-matched declaration file (`loader.py`, `asset.py`, `loaders.py`, `assets.py`, `factory.py`,
`checks.py`; see [The `python/nodes/` folder](../python-nodes/overview.md#the-pythonnodes-folder))
plus `main.py`, optional role files (`models.py`, `types.py`, `constants.py`, `exceptions.py`),
and `_helpers/`:

```python
# python/nodes/orders/partner_export/asset.py
from sqlbuild.assets import AssetContext, asset
from sqlbuild.executor.python_nodes.models import PythonNodeResult
from python.providers.partner_files.provider import PartnerFiles
from python.nodes.orders.partner_export.main import main

@asset(description="Write the daily partner orders file.")
def partner_export(ctx: AssetContext, *, partner_files: PartnerFiles) -> PythonNodeResult:
    return main(ctx=ctx, partner_files=partner_files)
```

- **Declaration files (`004`, `005`, `007`, `011`):** One declaration per file; body is only
  `return main(ctx=ctx, ...)` with keyword arguments; `ctx` positional, annotated providers after
  `*`; assets/checks use `description=` (no docstring), loaders inherit description from their
  managed source.
- **`main.py` (`003`, `006`):** Contains one `main()` annotated with its return type
  (`PythonNodeResult` / `PythonNodeSkipResult` for assets; rows / `LoaderResult` /
  `LoaderSkipResult` / `None` for loaders). Move extra functions to `_helpers/`.
- **Imports (`008`):** Import only the unit's own modules, domain role files, `python/nodes/utils/`,
  provider role files (`provider.py`, `models.py`, etc.), and other node declarations for `depends_on`.
- **Checks & factories (`009`, `010`, `012`):** Unit checks live in `checks.py` and depend on the
  unit's node; factories loop over specs from `constants.py`/`models.py` and pass explicit `name=`.

## Laying out providers

`SQBRPYTHON013`–`SQBRPYTHON015` place each provider in `python/providers/<capability>/provider.py`
(one public `Provider` subclass) alongside optional role files, `_helpers/`, and `_classes/`.
Private `_helpers/` and `_classes/` cannot be imported from outside the provider folder, and
providers may only import `python/nodes/utils/` (never domain nodes or `orchestration/`).

## Laying out sensors and calendars

`SQBRPYTHON016`–`SQBRPYTHON020` place each sensor and calendar at
`orchestration/<sensors|calendars>/<domain>/<capability>.py` (one declaration, `description=`
without a docstring, private support in `_models.py`, `_types.py`, `_constants.py`,
`_exceptions.py`, `_helpers/`). Sensors/calendars import only providers, `python/nodes/utils/`,
and their own domain support; nothing outside `orchestration/` imports them.

## Testing Python

`SQBRPYTHON021` requires pytest modules under `tests/python/nodes/`, `tests/python/providers/`,
and `tests/orchestration/` ([Python tests](../../cli/test.md#python-tests)) to mirror the module they
test. `SQBRPYTHON701`–`SQBRPYTHON724` enforce table-driven tests using frozen dataclasses in a
sibling `_test_types.py`:

```python
# tests/python/nodes/orders/storefront_import/_helpers/_test_types.py
from dataclasses import dataclass

@dataclass(frozen=True)
class RowMappingTestCase:
    description: str
    status: str
    expected_label: str
```

```python
# tests/python/nodes/orders/storefront_import/_helpers/test_row_mapping.py
import pytest
from python.nodes.orders.storefront_import._helpers.row_mapping import status_label
from tests.python.nodes.orders.storefront_import._helpers._test_types import RowMappingTestCase

@pytest.mark.parametrize(
    "test_case",
    [
        RowMappingTestCase(description="shipped orders", status="S", expected_label="shipped"),
        RowMappingTestCase(description="open orders", status="O", expected_label="open"),
    ],
    ids=lambda case: case.description,
)
def test_given_a_status_when_mapping_then_returns_its_label(test_case: RowMappingTestCase) -> None:
    assert status_label(test_case.status) == test_case.expected_label
```

Tests must use absolute imports, no conditionals or top-level helpers, `test_given_<state>_when_<action>_then_<outcome>` names, and `expected_` assertions on `test_case`.

## Keeping compile-time Python pure

`SQBRPYTHON022` rejects subprocess, network, database, or remote-client calls reachable from
module scope, class bodies, or `@factory` bodies during `sqb compile` (runtime calls inside node
bodies, `main()`, and provider methods are allowed). Keep factory specs in `constants.py` or
`models.py`; if a factory must load specs dynamically, approve the specific boundary function:

```toml
[rules.rule_options.SQBRPYTHON022]
approved_loader_boundaries = [
  "python.nodes.inventory.warehouse_snapshots._helpers.spec_loading.load_warehouse_specs",
]
```

## Rule families

Run `sqb rules list SQBRPYTHON` for all codes and `sqb rules show <code>` for exact remediation:

| Code range | Scope | Checks |
| --- | --- | --- |
| `SQBRPYTHON001`–`002` | `python/nodes/` | Domain-first root layout; no generic package names |
| `SQBRPYTHON003`–`012` | `python/nodes/` | Node unit structure, `main()` delegation, signatures, imports, factories |
| `SQBRPYTHON013`–`015` | `python/providers/` | Capability folder layout, single `Provider`, import boundaries |
| `SQBRPYTHON016`–`020` | `orchestration/` | Sensor/calendar paths, private support, import direction, no docstrings |
| `SQBRPYTHON021`, `701`–`724` | `tests/` | Mirrored test layout and dataclass-parametrized pytest conventions |
| `SQBRPYTHON022` | All | No compile-time network, subprocess, or database side effects |
| `SQBRPYTHON101`–`105` | All | Type annotations on parameters, returns, module vars, class attrs, and locals |
| `SQBRPYTHON201`–`208` | All | Single-line docstrings, no standalone comments, structured errors, no magic literals |
| `SQBRPYTHON301`–`307` | All / `python/nodes/` | Absolute imports, no star imports, domain boundaries, reachability (`306` opt-in) |
| `SQBRPYTHON401`–`404` | All | Return-type contracts for validator, predicate, value, and iterator names |
| `SQBRPYTHON501`–`511` | All | Function size/complexity caps, mutation hygiene (`507` opt-in), frozen results |
| `SQBRPYTHON601`–`627` | All / `python/nodes/` | Role-file purity (`models`/`types`/`constants`/`exceptions`), container sizes, file lines |

## Rule options

Configure size limits and approved boundaries by exact code under `[rules.rule_options.<code>]`:

| Rule | Option | Default | Meaning |
| --- | --- | --- | --- |
| `SQBRPYTHON501` / `502` / `503` | `max_statements` / `max_distinct_calls` / `max_locals` | `40` / `20` / `20` | Limits per `main` function |
| `SQBRPYTHON504` / `505` | `max_arguments` / `max_statements_global` | `10` / `70` | Limits for any function |
| `SQBRPYTHON610` / `611` | `max_helpers_container_modules` / `max_main_container_modules`, `max_role_depth` | `10` / `20`, `1` | Container breadth and nesting depth |
| `SQBRPYTHON615` | `min_shared_domain_prefix_packages` | `2` | Shared domain prefix threshold (`0` disables) |
| `SQBRPYTHON627` | `max_file_lines` | `2000` | Max lines per Python file |
| `SQBRPYTHON022` | `approved_loader_boundaries` | none | Fully qualified functions excluded from compile-time purity walk |

Exceptions and ignores follow standard Rule syntax ([Findings and exceptions](findings-and-exceptions.md)).
