"""Independent compile workloads layered on the full project."""

from pathlib import PurePosixPath

PARTS = ("sql", "scopes", "tests", "python", "providers")
AREAS = 60
SIZES = (3, 4, 4, 5, 6, 7, 8, 10, 12, 14, 17, 20, 24, 30, 40, 62)
CLIENTS = (
    "boto3",
    "sqlalchemy",
    "pandas",
    "polars",
    "paramiko",
    "clickhouse_connect",
    "snowflake.connector",
    "pyarrow",
    "yaml",
    "json",
    "csv",
    "logging",
)
MEASURES = (
    ("net_amount", "NUMBER(18, 2)"),
    ("large_amount", "NUMBER(18, 2)"),
    ("orders_count", "INT"),
    ("max_lag_days", "INT"),
    ("average_previous_amount", "FLOAT"),
)


def section(i: int, area: int, k: int, scoped: bool, macro_every: int) -> str:
    floor = f'@const("planning_{area:02d}_min_amount")' if scoped and i < 12 else "10"
    gross = (
        f"@sql.planning_{area:02d}_net(o.gross_amount, o.discount_amount)"
        if scoped and i % macro_every == 0
        else "COALESCE(o.gross_amount, 0) - COALESCE(o.discount_amount, 0)"
    )
    side = "first_orders" if i % 2 == 0 else "second_orders"
    days = 7 * (i + 1) + k % 5
    return f"""base_{i} AS (
  SELECT
    o.order_id,
    o.region_code,
    o.placed_date_local AS business_date,
    CAST({gross} AS NUMBER(18, 2)) AS net_amount,
    CASE
      WHEN o.gross_amount >= {floor} * {i + 3} THEN 'large'
      WHEN o.gross_amount >= {floor} THEN 'medium'
      WHEN o.is_gift THEN 'gift'
      ELSE 'small'
    END AS order_band,
    CAST(COALESCE(o.line_skus_count, 0) AS INT) AS skus_count,
    DATEDIFF('day', o.placed_at_utc, o.source_loaded_at) AS load_lag_days
  FROM {side} AS o
  WHERE o.placed_at_utc >= DATEADD('day', -{days}, '2026-03-31'::TIMESTAMP_NTZ)
    AND o.region_code IS NOT NULL
    AND COALESCE(o.line_skus_count, 0) < {500 + i}
),

ranked_{i} AS (
  SELECT
    b.*,
    SUM(b.net_amount) OVER (PARTITION BY b.region_code, b.business_date) AS day_amount,
    LAG(b.net_amount) OVER (PARTITION BY b.region_code \
ORDER BY b.business_date, b.order_id) AS previous_amount
  FROM base_{i} AS b
  QUALIFY ROW_NUMBER() OVER (PARTITION BY b.order_id ORDER BY b.business_date DESC, b.order_id) = 1
),

daily_{i} AS (
  SELECT
    r.region_code,
    r.business_date,
    CAST(SUM(r.net_amount) AS NUMBER(18, 2)) AS net_amount_{i},
    CAST(SUM(CASE WHEN r.order_band = 'large' THEN r.net_amount ELSE 0 END) \
AS NUMBER(18, 2)) AS large_amount_{i},
    CAST(COUNT(DISTINCT r.order_id) AS INT) AS orders_count_{i},
    CAST(MAX(r.load_lag_days) AS INT) AS max_lag_days_{i},
    CAST(AVG(NULLIF(r.previous_amount, 0)) AS FLOAT) AS average_previous_amount_{i}
  FROM ranked_{i} AS r
  GROUP BY r.region_code, r.business_date
),
"""


def long_model(
    area: int, k: int, up: tuple[str, str], scoped: bool, previous: str | None, macro_every: int
) -> str:
    n = SIZES[(k * 7) % len(SIZES)]
    typed = "".join(f"    {m}_{i} (type {t}),\n" for i in range(n) for m, t in MEASURES)
    picks = "".join(
        f"    COALESCE(d{i}.{m}_{i}, 0) AS {m}_{i},\n" for i in range(n) for m, _ in MEASURES
    )
    joins = "".join(
        f"  LEFT JOIN daily_{i} AS d{i}\n"
        f"    ON d{i}.region_code = k.region_code\n"
        f"    AND d{i}.business_date = k.business_date\n"
        for i in range(n)
    )
    keys = "\n  UNION DISTINCT\n".join(
        f"  SELECT region_code, business_date FROM daily_{i}" for i in range(n)
    )
    prior = (
        f'  LEFT JOIN __ref("{previous}") AS p\n'
        "    ON p.region_code = k.region_code\n"
        "    AND p.business_date = k.business_date\n"
        if previous
        else ""
    )
    prior_value = "p.net_amount_0" if previous else "NULL"
    return f"""MODEL (
  description "Planned demand {k:04d} for planning area {area:02d}",
  materialized table,
  columns (
    region_code (type VARCHAR, audits [not_null]),
    business_date (type DATE),
{typed}    prior_plan_amount (type NUMBER(18, 2)),
  ),
);

WITH first_orders AS (
  SELECT *
  FROM __ref("{up[0]}")
),

second_orders AS (
  SELECT *
  FROM __ref("{up[1]}")
),

{chr(10).join(section(i, area, k, scoped, macro_every) for i in range(n))}
keys AS (
{keys}
),

final AS (
  SELECT
    k.region_code,
    k.business_date,
{picks}    CAST({prior_value} AS NUMBER(18, 2)) AS prior_plan_amount
  FROM keys AS k
{joins}{prior})

SELECT *
FROM final
"""


def fixture(name: str, case: int) -> str:
    rows = []
    for r in range(4 + case):
        rows.append(f"""  SELECT
    CAST('O{r + 1}' AS VARCHAR) AS order_id,
    CAST('R{r % 3}' AS VARCHAR) AS region_code,
    CAST('2026-03-{10 + r} 09:00:00'::TIMESTAMP_NTZ AS TIMESTAMP_NTZ) AS placed_at_utc,
    CAST({(r + 1) * 12 + case}.50 AS NUMBER(18, 2)) AS gross_amount,
    CAST({r}.25 AS NUMBER(18, 2)) AS discount_amount,
    CAST({"TRUE" if r % 4 == 0 else "FALSE"} AS BOOLEAN) AS is_gift,
    CAST({r + 1} AS INT) AS line_skus_count,
    CAST('2026-03-{10 + r}'::DATE AS DATE) AS placed_date_local,
    CAST('2026-03-{11 + r} 01:00:00'::TIMESTAMP_NTZ AS TIMESTAMP_NTZ) AS source_loaded_at""")
    return f"__ref__{name} AS (\n" + "\n  UNION ALL\n".join(rows) + "\n)"


def unit_test(name: str, up: tuple[str, str], previous: str | None, case: int) -> str:
    parts = [fixture(u, case) for u in up]
    if previous:
        parts.append(
            f"__ref__{previous} AS (\n"
            "  SELECT\n"
            "    CAST('R0' AS VARCHAR) AS region_code,\n"
            "    '2026-03-10'::DATE AS business_date,\n"
            "    CAST(5 AS NUMBER(18, 2)) AS net_amount_0\n"
            ")"
        )
    parts.append(
        f"__assert__case_{case}_has_no_blank_region AS (\n"
        "  SELECT *\n"
        f'  FROM __ref("{name}")\n'
        f"  WHERE region_code IS NULL OR orders_count_0 < {-case}\n"
        ")"
    )
    return (
        f'TEST (name "{name}__case_{case}_keeps_every_region");\n\nWITH '
        + ",\n\n".join(parts)
        + "\n\nSELECT 1\n"
    )


def scopes(files: dict[str, str]) -> None:
    for a in range(AREAS):
        root = f"sql/models/intermediate/planning/area_{a:02d}/_sqlbuild"
        files[f"{root}/_constants/planning_{a:02d}_min_amount.sql"] = (
            f"CONSTANT (name planning_{a:02d}_min_amount, value {20 + a});\n"
        )
        files[f"{root}/_macros/sql/planning_{a:02d}_net.sql"] = """MACRO (
  description "Amount after discount, never negative",
  arguments (gross NUMBER, discount NUMBER),
  returns NUMBER,
);

GREATEST(COALESCE(@gross, 0) - COALESCE(@discount, 0), 0)
"""
        files[
            f"tests/unit/macros/models/intermediate/planning/area_{a:02d}/test_planning_{a:02d}_net__floors_at_zero.sql"
        ] = f"""TEST (mode macro, name "planning_{a:02d}_net__floors_at_zero");

WITH cases AS (
  SELECT v.gross, v.discount
  FROM VALUES (100, 30), (10, 30) AS v(gross, discount)
),

__macro_actual__ AS (
  SELECT
    c.gross,
    @sql.planning_{a:02d}_net(c.gross, c.discount) AS net,
    @const("planning_{a:02d}_min_amount") AS minimum
  FROM cases AS c
),

__macro_expected__ AS (
  SELECT v.gross, v.net, {20 + a} AS minimum
  FROM VALUES (100, 70), (10, 0) AS v(gross, net)
)

SELECT 1
"""


HEAD = "from __future__ import annotations\n\nimport logging\nfrom collections.abc import Mapping\n"


def helpers(tag: str, calls: list[str], count: int = 3) -> str:
    out = []
    for f in range(count):
        call = calls[f % len(calls)] if calls else None
        use = f"    values = {call}(values=values, limit=limit - 1)\n" if call else ""
        out.append(f'''def {tag}_step_{f}(*, values: Mapping[str, object], \
limit: int = {f + 5}) -> dict[str, object]:
    """Normalise one batch for step {f}: drop blanks, clip text and count what changed."""

    if limit <= 0:
        return dict(values)
    cleaned: dict[str, object] = {{}}
    changed: int = 0
    for key, value in sorted(values.items()):
        if value is None or (isinstance(value, str) and not value.strip()):
            changed += 1
            continue
        if isinstance(value, str) and len(value) > {80 + f * 10}:
            cleaned[key.lower()] = value[:{80 + f * 10}].rstrip()
            changed += 1
        elif isinstance(value, (list, tuple)):
            cleaned[key.lower()] = [item for item in value if item is not None][:limit * {f + 2}]
        else:
            cleaned[key.lower()] = value
    values = cleaned
{use}    logger.debug("%s step {f} changed %d of %d values", "{tag}", changed, len(cleaned))
    return dict(values)
''')
    return "\n\n".join(out)


def python_nodes(files: dict[str, str]) -> None:
    # Every tenth module ends a chain. The other modules fan out to three earlier ones.
    for i in range(90):
        deps = sorted(d for d in (i - 1, i - 8, i - 15) if d >= 0 and i % 10)
        imports = "".join(
            f"from python.nodes.shared.platform.part_{d:03d} import part_{d:03d}_step_0\n"
            for d in deps
        )
        files[f"python/nodes/shared/platform/part_{i:03d}.py"] = (
            f'"""Shared platform helpers, part {i}."""\n\n'
            f"{HEAD}\n"
            f"{imports}\n"
            "logger = logging.getLogger(__name__)\n\n\n"
            + helpers(f"part_{i:03d}", [f"part_{d:03d}_step_0" for d in deps])
        )
    for u in range(185):
        root = f"python/nodes/platform_jobs/group_{u % 20:02d}/job_{u:03d}"
        package = root.replace("/", ".")
        parts = sorted(89 - (u + j * 13) % 40 for j in range(4))
        files[f"{root}/constants.py"] = (
            f'"""Constants of job {u}."""\n\n'
            f'JOB_NAME: str = "job_{u:03d}"\n'
            f"BATCH_SIZE: int = {100 + u}\n"
            f"RETRIES: int = {u % 4 + 1}\n"
        )
        files[f"{root}/models.py"] = f'''"""Records of job {u}."""

from dataclasses import dataclass


@dataclass(frozen=True, kw_only=True)
class JobSummary:
    """What one run of the job did."""

    name: str
    rows: int
    batches: int
'''
        imports = "".join(
            f"from python.nodes.shared.platform.part_{p:03d} import part_{p:03d}_step_1\n"
            for p in parts
        )
        steps = helpers("job", [f"part_{p:03d}_step_1" for p in parts], 4)
        files[f"{root}/main.py"] = f'''"""Run job {u}."""

{HEAD}
from {package}.constants import BATCH_SIZE, JOB_NAME
from {package}.models import JobSummary
{imports}
logger = logging.getLogger(__name__)


{steps}

def main(*, values: Mapping[str, object]) -> JobSummary:
    """Clean the batch in four steps and report it."""

    for step in (job_step_0, job_step_1, job_step_2, job_step_3):
        values = step(values=values)
    return JobSummary(name=JOB_NAME, rows=len(values), batches=len(values) // BATCH_SIZE + 1)
'''
        files[f"{root}/assets.py"] = f'''"""Assets of job {u}, one per slice."""

from collections.abc import Callable

from sqlbuild.assets import AssetContext, asset
from sqlbuild.factories import factory

from {package}.main import main


@factory
def platform_jobs_{u:03d}() -> list[Callable[..., object]]:
    """One asset for each slice of job {u}."""
    nodes: list[Callable[..., object]] = []
    for slice_number in range(3):

        @asset(name=f"platform_job_{u:03d}_{{slice_number}}", \
description=f"Publish slice {{slice_number}} of job {u}.", tags=["platform_jobs"])
        def publish(ctx: AssetContext, *, slice_number: int = slice_number):
            """Publish one slice."""
            summary = main(values={{"slice": slice_number, "job": {u}}})
            return ctx.result(metadata={{"rows": summary.rows}}, materialized=True)

        nodes.append(publish)
    return nodes
'''


def providers(files: dict[str, str]) -> None:
    for c, client in enumerate(CLIENTS):
        name = f"client_{c:02d}"
        root = f"python/providers/{name}"
        for h in range(6):
            files[f"{root}/_helpers/step_{h}.py"] = (
                f'"""Helpers of {name}, part {h}."""\n\n'
                f"{HEAD}\n"
                "logger = logging.getLogger(__name__)\n\n\n" + helpers(f"{name}_{h}", [])
            )
        imports = "".join(
            f"from python.providers.{name}._helpers.step_{h} import {name}_{h}_step_0\n"
            for h in range(6)
        )
        calls = "".join(f"        values = {name}_{h}_step_0(values=values)\n" for h in range(6))
        files[f"{root}/provider.py"] = f'''"""A client over {client}."""

import {client}
{imports}from sqlbuild.providers import Provider


class Client{c:02d}(Provider):
    """Send records through {client}."""

    provider_name = "{name}"

    def send(self, record: object) -> str:
        """Clean and describe one record."""
        values = {{"record": str(record), "client": {client}.__name__}}
{calls}        return str(values)
'''
    files[
        "python/event_sinks/publish_events.py"
    ] = '''"""Publish lifecycle events through a provider."""

from python.providers.client_00.provider import Client00
from sqlbuild.event_sinks import LifecycleEvent, lifecycle_event_sink


@lifecycle_event_sink(name="publish_events", event_kinds={"run"}, min_severity="error")
def publish_events(event: LifecycleEvent, client_00: Client00) -> None:
    """Hand each event to the provider."""
    client_00.send(event)
'''


def add_heavy(files: dict[str, str], parts: tuple[str, ...], macro_every: int) -> None:
    if "sql" in parts:
        names = sorted(
            PurePosixPath(p).stem
            for p in files
            if p.startswith("sql/models/intermediate/")
            and PurePosixPath(p).match("int_shop_*__orders.sql")
        )
        for k in range(1200):
            area = k % AREAS
            up = (names[k % len(names)], names[(k * 3 + 1) % len(names)])
            # Chains of three in each area keep the impact of an edit local.
            prefix = f"int_planning_{area:02d}__demand_"
            previous = f"{prefix}{k - AREAS:04d}" if k // AREAS % 3 else None
            name = f"{prefix}{k:04d}"
            folder = f"intermediate/planning/area_{area:02d}"
            files[f"sql/models/{folder}/{name}.sql"] = long_model(
                area, k, up, "scopes" in parts, previous, macro_every
            )
            if "tests" in parts:
                for case in range(3):
                    files[
                        f"tests/unit/{folder}/test_{name}__case_{case}_keeps_every_region.sql"
                    ] = unit_test(name, up, previous, case)
    if "scopes" in parts:
        scopes(files)
    if "python" in parts:
        python_nodes(files)
    if "providers" in parts:
        providers(files)
