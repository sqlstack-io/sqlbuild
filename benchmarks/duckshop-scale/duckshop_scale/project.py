"""Assemble the whole DuckShop Scale project in memory, deterministically.

The business, its source systems and their tables come from DuckShop 10K (`duckshop10k.world` and
`duckshop10k.specs`); this module writes them as DuckDB SQL that a local build runs end to end,
with orchestration shaped like a production nightly group.
"""

from __future__ import annotations

from dataclasses import dataclass

from duckshop10k.core import Column, Model, Project, cte, query
from duckshop10k.declarations import CURRENCY_EXPONENT
from duckshop10k.project import _STAGING_FOLDER
from duckshop10k.specs import ARCHETYPES, Archetype, Field
from duckshop10k.world import REGIONS, Instance, instances, storefront_instances

from duckshop_scale import GENERATOR_VERSION, PROJECT_NAME

#: How many instances of each source system the project integrates, and how many of each system's
#: tables. Together they size the project like the production one: about 3,300 nodes.
INSTANCE_LIMITS: dict[str, int] = {
    "storefront": 26,
    "marketplace": 10,
    "carrier": 12,
    "warehouse": 14,
    "store": 24,
    "supplier": 16,
    "gateway": 6,
    "ad_network": 10,
    "messaging": 4,
    "affiliate": 6,
    "support": 3,
    "ledger": 10,
    "wholesale": 6,
    "returns": 6,
    "catalogue": 1,
}
TABLE_LIMITS: dict[str, int] = {
    "storefront": 12,
    "marketplace": 8,
    "warehouse": 10,
    "store": 8,
    "ledger": 10,
}

#: Rows in each generated raw table, and in the busiest ones, so a build does real work.
ROWS = 6_000
BUSY_ROWS = 40_000
BUSY_TABLES = frozenset(
    {
        "orders",
        "order_lines",
        "transactions",
        "transaction_lines",
        "gl_entries",
        "stock_movements",
        "picks",
        "tracking_events",
    }
)
#: Rows each Python loader yields per run.
LOADER_ROWS = 2_000

STATUSES = ("placed", "paid", "shipped", "delivered", "cancelled")
CODES = ("alpha", "bravo", "charlie", "delta", "echo", "foxtrot")

# Failures on purpose, so the failure UI always has something to show. Each names its node.
#: A conformed model casts a carrier's free-text weight class, which some rows give as "n/a".
FAILING_CONFORMED = ("carrier", 2, "invoices")
#: A store's overview parses an invalid accounting date.
FAILING_OVERVIEW = ("store", 5)
#: A marketplace partner's API is down, so its loader raises.
FAILING_LOADER = ("marketplace", 3)
#: Duplicate return keys from one store fail the `unique` audit of the store returns fact.
DUPLICATE_KEYS = ("store", 1, "returns")
#: Disputes arrive with a status nobody listed, failing an `accepted_values` audit.
UNLISTED_STATUS_TABLE = ("gateway", "disputes")


@dataclass(frozen=True)
class Col:
    """One generated column: its name, DuckDB type and SQL expression over the row number `i`."""

    name: str
    type: str
    role: str
    sql: str


def _salt(text: str) -> int:
    return sum(ord(character) for character in text) % 97


_RESERVED = frozenset({"default", "primary", "order", "group", "limit", "end"})


def _field_column(field: Field, instance: Instance) -> Col:
    if field.stem in _RESERVED:
        field = Field(f"is_{field.stem}", field.role, field.in_payload)
    s = _salt(field.stem)
    role = field.role
    if role == "ts":
        return Col(
            f"{field.stem}_at",
            "TIMESTAMP",
            role,
            f"TIMESTAMP '2026-01-01 00:00:00' + to_seconds(i * 53 + {s})",
        )
    if role == "date":
        return Col(
            f"{field.stem}_on",
            "DATE",
            role,
            f"DATE '2026-01-01' + CAST((i + {s}) % 365 AS INTEGER)",
        )
    if role == "amount":
        return Col(f"{field.stem}_minor", "BIGINT", role, f"(i * 7919 + {s}) % 250000")
    if role in ("int", "qty"):
        return Col(field.stem, "BIGINT", role, f"1 + (i + {s}) % 9")
    if role == "bool":
        return Col(field.stem, "BOOLEAN", role, f"(i + {s}) % 5 = 0")
    if role == "rate":
        return Col(field.stem, "DOUBLE", role, f"((i + {s}) % 1000) / 1000.0")
    if role == "array":
        return Col(f"{field.stem}_count", "BIGINT", role, f"(i + {s}) % 4")
    if role == "currency":
        return Col(field.stem, "VARCHAR", role, f"'{instance.currency}'")
    if role == "status":
        values = ", ".join(f"'{value}'" for value in STATUSES)
        return Col(field.stem, "VARCHAR", role, f"[{values}][1 + (i * 3 + {s}) % 5]")
    if role == "code":
        values = ", ".join(f"'{value}'" for value in CODES)
        return Col(field.stem, "VARCHAR", role, f"[{values}][1 + (i + {s}) % 6]")
    if role == "id":
        prefix = field.stem[:3].upper()
        return Col(
            field.stem,
            "VARCHAR",
            role,
            f"'{prefix}' || lpad(CAST((i * 31 + {s}) % 50000 AS VARCHAR), 6, '0')",
        )
    if role == "sku":
        return Col(
            field.stem,
            "VARCHAR",
            role,
            f"'SKU-' || lpad(CAST((i * 13 + {s}) % 4000 AS VARCHAR), 5, '0')",
        )
    if role == "email":
        return Col(
            field.stem, "VARCHAR", role, "'user' || CAST(i % 9000 AS VARCHAR) || '@example.com'"
        )
    if role == "object":
        return Col(field.stem, "VARCHAR", role, "'{\"k\": ' || CAST(i % 10 AS VARCHAR) || '}'")
    if role == "url":
        return Col(field.stem, "VARCHAR", role, "'https://example.com/p/' || CAST(i AS VARCHAR)")
    if role == "country":
        return Col(field.stem, "VARCHAR", role, f"'{instance.region.upper()}'")
    return Col(field.stem, "VARCHAR", role, f"'{field.stem} ' || CAST(i % 997 AS VARCHAR)")


@dataclass(frozen=True)
class Table:
    """One raw table of one instance, and the names of the models built from it."""

    instance: Instance
    archetype: Archetype
    columns: tuple[Col, ...]
    loaded: bool

    @property
    def system(self) -> str:
        return self.instance.system

    @property
    def name(self) -> str:
        return self.archetype.table

    @property
    def source(self) -> str:
        return f"raw_{self.instance.code}__{self.name}"

    @property
    def staging(self) -> str:
        return f"stg_{self.instance.code}__{self.name}"

    @property
    def conformed(self) -> str:
        return f"int_{self.instance.code}__{self.name}"

    @property
    def key(self) -> str:
        return self.archetype.key


def _columns(instance: Instance, archetype: Archetype) -> tuple[Col, ...]:
    rows = BUSY_ROWS if archetype.table in BUSY_TABLES else ROWS
    key_mod = (
        f"i % {rows - 25}"
        if DUPLICATE_KEYS[0] == instance.system and DUPLICATE_KEYS[2] == archetype.table
        else "i"
    )
    columns = [
        Col(
            archetype.key,
            "VARCHAR",
            "key",
            f"'{instance.code}-{archetype.table}-' || CAST({key_mod} AS VARCHAR)",
        )
    ]
    seen = {archetype.key}
    for field in archetype.fields:
        column = _field_column(field, instance)
        if column.name in seen:
            continue
        seen.add(column.name)
        columns.append(column)
    columns.append(
        Col(
            "loaded_at", "TIMESTAMP", "loaded_at", "TIMESTAMP '2026-03-31 00:00:00' + to_seconds(i)"
        )
    )
    return tuple(columns)


def selected_instances() -> dict[str, tuple[Instance, ...]]:
    systems = {"storefront": storefront_instances(), **instances()}
    return {system: systems[system][:limit] for system, limit in INSTANCE_LIMITS.items()}


def tables() -> list[Table]:
    result: list[Table] = []
    for system, values in selected_instances().items():
        archetypes = ARCHETYPES[system][: TABLE_LIMITS.get(system, len(ARCHETYPES[system]))]
        for instance in values:
            for position, archetype in enumerate(archetypes):
                result.append(
                    Table(instance, archetype, _columns(instance, archetype), loaded=position == 0)
                )
    return result


def _nth(system: str, index: int) -> Instance:
    return selected_instances()[system][index]


def _raw_select(table: Table) -> str:
    rows = BUSY_ROWS if table.name in BUSY_TABLES else ROWS
    items = ",\n".join(f"  {column.sql} AS {column.name}" for column in table.columns)
    return f"SELECT\n{items}\nFROM range({rows}) AS t(i)"


def _sources(project: Project, all_tables: list[Table]) -> None:
    by_system: dict[str, list[Table]] = {}
    for table in all_tables:
        by_system.setdefault(table.system, []).append(table)
    for system, system_tables in by_system.items():
        lines = ["sources:"]
        for table in system_tables:
            lines.append(f"  - name: {table.source}")
            lines.append(f"    description: Raw {table.name} from the {table.instance.label}")
            if table.loaded:
                lines.append("    managed: true")
                lines.append("    columns:")
                for column in table.columns:
                    lines.append(f"      - name: {column.name}")
                    lines.append(f"        type: {_loaded_type(column)}")
            else:
                lines.append("    expression: |")
                lines.extend(f"      {line}" for line in _raw_select(table).splitlines())
        project.write(f"sql/sources/{_STAGING_FOLDER[system]}.yml", "\n".join(lines) + "\n")


def _loaded_type(column: Col) -> str:
    # A loader's Python values arrive as SQLLoad types: whole numbers BIGINT, text VARCHAR.
    return column.type


def _staging(project: Project, table: Table) -> None:
    folder = f"sql/models/staging/{_STAGING_FOLDER[table.system]}/{table.instance.code}"
    items = [f"CAST({column.name} AS {column.type}) AS {column.name}" for column in table.columns]
    items.insert(1, f"'{table.instance.code}' AS instance_code")
    body = "SELECT\n" + ",\n".join(f"  {item}" for item in items)
    body += f'\nFROM __source("{table.source}")'
    columns = [Column(c.name, c.type) for c in table.columns]
    columns.insert(1, Column("instance_code", "VARCHAR"))
    project.add(
        Model(
            table.staging,
            folder,
            "staging",
            f"{table.name.replace('_', ' ').capitalize()} from the {table.instance.label}, "
            "typed and tagged with its instance",
            columns,
            body,
            tags=["staging", table.system],
        )
    )


def _conformed_columns(table: Table) -> list[Col]:
    result: list[Col] = []
    for column in table.columns:
        if column.role == "amount":
            stem = column.name.removesuffix("_minor")
            result.append(
                Col(
                    f"{stem}_amount",
                    "DOUBLE",
                    "amount",
                    f"CAST(s.{column.name} AS DOUBLE) / power(10, c.minor_unit_exponent)",
                )
            )
        else:
            result.append(Col(column.name, column.type, column.role, f"s.{column.name}"))
    result.insert(1, Col("instance_code", "VARCHAR", "code", "s.instance_code"))
    result.insert(2, Col("region_code", "VARCHAR", "code", f"'{table.instance.region}'"))
    result.insert(
        3, Col("reporting_currency", "VARCHAR", "currency", f"'{table.instance.currency}'")
    )
    return result


def _conformed(project: Project, table: Table) -> list[Col]:
    folder = f"sql/models/intermediate/{_STAGING_FOLDER[table.system]}/{table.instance.code}"
    columns = _conformed_columns(table)
    items = [f"CAST({column.sql} AS {column.type}) AS {column.name}" for column in columns]
    instance = table.instance
    if (table.system, table.name) == (
        FAILING_CONFORMED[0],
        FAILING_CONFORMED[2],
    ) and instance == _nth(FAILING_CONFORMED[0], FAILING_CONFORMED[1]):
        items.append(
            f"CAST(CASE WHEN s.{table.key} LIKE '%7' THEN 'n/a' ELSE '1' END AS INTEGER)"
            " AS weight_class"
        )
        columns.append(Col("weight_class", "INTEGER", "int", ""))
    body = query(
        [
            cte("staged", f'SELECT *\nFROM __ref("{table.staging}")'),
            cte("currencies", 'SELECT *\nFROM __seed("currencies")'),
            cte(
                "final",
                "SELECT\n"
                + ",\n".join(f"  {item}" for item in items)
                + "\nFROM staged AS s\nLEFT JOIN currencies AS c\n"
                + f"  ON c.currency_code = '{instance.currency}'",
            ),
        ]
    )
    project.add(
        Model(
            table.conformed,
            folder,
            "intermediate",
            f"{table.name.replace('_', ' ').capitalize()} from the {instance.label} in the "
            "shared shape: amounts in major units, tagged with region and currency",
            [Column(c.name, c.type) for c in columns],
            body,
            tags=["intermediate", table.system],
        )
    )
    return columns


def _union(
    project: Project, system: str, table_name: str, members: list[Table], columns: list[Col]
) -> Model:
    folder = f"sql/models/intermediate/{_STAGING_FOLDER[system]}"
    names = [column.name for column in columns if column.name != "weight_class"]
    selects = [
        "SELECT\n"
        + ",\n".join(f"  {name}" for name in names)
        + f'\nFROM __ref("{member.conformed}")'
        for member in members
    ]
    return project.add(
        Model(
            f"int_{system}__{table_name}",
            folder,
            "intermediate",
            f"Every {system} instance's {table_name.replace('_', ' ')} in one table",
            [Column(c.name, c.type) for c in columns if c.name != "weight_class"],
            "\nUNION ALL\n".join(selects),
            tags=["intermediate", system],
        )
    )


def _daily(project: Project, union: Model, columns: list[Col]) -> Model | None:
    ts = next((c for c in columns if c.role == "ts"), None)
    amounts = [c for c in columns if c.role == "amount"]
    if ts is None or not amounts:
        return None
    measures = [f"CAST(SUM({c.name}) AS DOUBLE) AS {c.name}_total" for c in amounts]
    body = (
        "SELECT\n"
        f"  CAST({ts.name} AS DATE) AS activity_date,\n  instance_code,\n  region_code,\n"
        "  CAST(COUNT(*) AS BIGINT) AS row_count,\n"
        + ",\n".join(f"  {m}" for m in measures)
        + f'\nFROM __ref("{union.name}")\nGROUP BY 1, 2, 3'
    )
    out = [
        Column("activity_date", "DATE"),
        Column("instance_code", "VARCHAR"),
        Column("region_code", "VARCHAR"),
        Column("row_count", "BIGINT"),
    ]
    out.extend(Column(f"{c.name}_total", "DOUBLE") for c in amounts)
    return project.add(
        Model(
            f"{union.name}__daily",
            union.folder,
            "intermediate",
            f"Daily totals of {union.name} by instance and region",
            out,
            body,
            tags=["intermediate", union.tags[1]],
        )
    )


def _history(project: Project, union: Model, system: str) -> None:
    folder = f"sql/models/intermediate/history/{_STAGING_FOLDER[system]}"
    config = [
        "materialized incremental",
        "incremental_strategy append",
        "cursor loaded_at",
        "cursor_type timestamp",
        "cursor_grain second",
        f"cursor_inputs (\n    {union.name} loaded_at,\n  )",
    ]
    names = [column.name for column in union.columns]
    body = "SELECT\n" + ",\n".join(f"  {name}" for name in names) + f'\nFROM __ref("{union.name}")'
    project.add(
        Model(
            f"{union.name}__history",
            folder,
            "intermediate",
            f"Every version of {union.name} kept incrementally by load time",
            [
                Column(c.name, c.type, audits=("not_null",) * (c.name == "loaded_at"))
                for c in union.columns
            ],
            body,
            config=config,
            tags=["intermediate", "history", system],
        )
    )


def _fact(project: Project, union: Model, system: str, table: Table) -> Model:
    folder = f"sql/models/marts/facts/{_STAGING_FOLDER[system]}"
    columns: list[Column] = []
    for column in union.columns:
        audits: tuple[str, ...] = ()
        if column.name == table.key:
            audits = ("not_null", "unique")
        elif column.name == "instance_code":
            audits = ("not_null",)
        elif column.name == "status":
            listed = [
                s
                for s in STATUSES
                if (system, table.name) != UNLISTED_STATUS_TABLE or s != "cancelled"
            ]
            values = ", ".join(f'"{s}"' for s in listed)
            audits = (f"accepted_values (values [{values}])",)
        columns.append(
            Column(column.name, column.type, audits=audits, nullable=column.name != table.key)
        )
    names = [column.name for column in union.columns]
    body = "SELECT\n" + ",\n".join(f"  {name}" for name in names) + f'\nFROM __ref("{union.name}")'
    return project.add(
        Model(
            f"fct_{system}__{table.name}",
            folder,
            "marts",
            f"Published {table.name.replace('_', ' ')} of every {system} instance",
            columns,
            body,
            tags=["marts", system],
        )
    )


def _monthly(project: Project, daily: Model, system: str) -> Model:
    folder = f"sql/models/marts/systems/{_STAGING_FOLDER[system]}"
    totals = [c for c in daily.columns if c.name.endswith("_total")]
    body = (
        "SELECT\n  CAST(date_trunc('month', activity_date) AS DATE) AS activity_month,\n"
        "  region_code,\n  CAST(SUM(row_count) AS BIGINT) AS row_count,\n"
        + ",\n".join(f"  CAST(SUM({c.name}) AS DOUBLE) AS {c.name}" for c in totals)
        + f'\nFROM __ref("{daily.name}")\nGROUP BY 1, 2'
    )
    columns = [
        Column("activity_month", "DATE"),
        Column("region_code", "VARCHAR"),
        Column("row_count", "BIGINT"),
        *(Column(c.name, "DOUBLE") for c in totals),
    ]
    name = daily.name.removeprefix("int_").removesuffix("__daily")
    return project.add(
        Model(
            f"rpt_{name}__monthly",
            folder,
            "marts",
            f"Monthly totals of {name.replace('__', ' ').replace('_', ' ')} by region",
            columns,
            body,
            tags=["marts", system],
        )
    )


def _summary(project: Project, system: str, monthly: list[Model]) -> Model:
    folder = f"sql/models/marts/systems/{_STAGING_FOLDER[system]}"
    selects = []
    for model in monthly:
        first_total = next(c.name for c in model.columns if c.name.endswith("_total"))
        selects.append(
            f"SELECT\n  '{model.name}' AS report_name,\n  activity_month,\n  region_code,\n"
            f'  row_count,\n  {first_total} AS amount_total\nFROM __ref("{model.name}")'
        )
    columns = [
        Column("report_name", "VARCHAR"),
        Column("activity_month", "DATE"),
        Column("region_code", "VARCHAR"),
        Column("row_count", "BIGINT"),
        Column("amount_total", "DOUBLE"),
    ]
    return project.add(
        Model(
            f"rpt_{system}__summary",
            folder,
            "marts",
            f"Monthly activity across every {system} report",
            columns,
            "\nUNION ALL\n".join(selects),
            tags=["marts", system],
        )
    )


def _overview(project: Project, instance: Instance, members: list[Table]) -> Model:
    folder = f"sql/models/marts/instances/{_STAGING_FOLDER[instance.system]}"
    chosen = members[:3]
    items = [f"'{instance.code}' AS instance_code", f"'{instance.region}' AS region_code"]
    for member in chosen:
        items.append(
            f'(SELECT CAST(COUNT(*) AS BIGINT) FROM __ref("{member.conformed}"))'
            f" AS {member.name}_rows"
        )
    accounting = (
        "'2026-02-30'"
        if (instance.system, instance) == (FAILING_OVERVIEW[0], _nth(*FAILING_OVERVIEW))
        else "'2026-03-31'"
    )
    items.append(f"CAST({accounting} AS DATE) AS accounting_date")
    columns = [
        Column("instance_code", "VARCHAR"),
        Column("region_code", "VARCHAR"),
        *(Column(f"{m.name}_rows", "BIGINT") for m in chosen),
        Column("accounting_date", "DATE"),
    ]
    return project.add(
        Model(
            f"rpt_{instance.code}__overview",
            folder,
            "marts",
            f"How much the {instance.label} sent in each of its main tables",
            columns,
            "SELECT\n" + ",\n".join(f"  {i}" for i in items),
            tags=["marts", instance.system],
        )
    )


def _scorecard(project: Project, region: str, overviews: list[Model]) -> Model:
    selects = [
        f"SELECT\n  instance_code,\n  CAST({m.columns[2].name} AS BIGINT) AS headline_rows\n"
        f'FROM __ref("{m.name}")'
        for m in overviews
    ]
    columns = [Column("instance_code", "VARCHAR"), Column("headline_rows", "BIGINT")]
    return project.add(
        Model(
            f"rpt_region_{region}__scorecard",
            "sql/models/marts/regions",
            "marts",
            f"Every source instance in {region} with its headline volume",
            columns,
            "\nUNION ALL\n".join(selects),
            tags=["marts", "regions"],
        )
    )


def _executive(project: Project, scorecards: list[Model], summaries: list[Model]) -> None:
    folder = "sql/models/marts/executive"
    region_selects = [
        f"SELECT\n  '{m.name}' AS input_name,\n  CAST(SUM(headline_rows) AS DOUBLE) AS measure\n"
        f'FROM __ref("{m.name}")'
        for m in scorecards
    ]
    system_selects = [
        f"SELECT\n  '{m.name}' AS input_name,\n  CAST(SUM(amount_total) AS DOUBLE) AS measure\n"
        f'FROM __ref("{m.name}")'
        for m in summaries
    ]
    columns = [Column("input_name", "VARCHAR"), Column("measure", "DOUBLE")]
    kpis = project.add(
        Model(
            "rpt_executive__kpis",
            folder,
            "marts",
            "One headline measure from every regional scorecard and system summary",
            columns,
            "\nUNION ALL\n".join(region_selects + system_selects),
            tags=["marts", "executive"],
        )
    )
    finance = next(m for m in summaries if m.name == "rpt_ledger__summary")
    pack = project.add(
        Model(
            "rpt_executive__board_pack",
            folder,
            "marts",
            "The board pack: every KPI beside the ledger's latest month",
            [
                Column("input_name", "VARCHAR"),
                Column("measure", "DOUBLE"),
                Column("ledger_amount", "DOUBLE"),
            ],
            query(
                [
                    cte("kpis", f'SELECT *\nFROM __ref("{kpis.name}")'),
                    cte(
                        "ledger",
                        f"SELECT CAST(SUM(amount_total) AS DOUBLE) AS ledger_amount\n"
                        f'FROM __ref("{finance.name}")',
                    ),
                    cte(
                        "final",
                        "SELECT\n  k.input_name,\n  k.measure,\n  l.ledger_amount\n"
                        "FROM kpis AS k\nCROSS JOIN ledger AS l",
                    ),
                ]
            ),
            tags=["marts", "executive"],
        )
    )
    project.add(
        Model(
            "rpt_executive__board_commentary",
            folder,
            "marts",
            "Each board pack measure with its share of the total, for the commentary",
            [
                Column("input_name", "VARCHAR"),
                Column("measure", "DOUBLE"),
                Column("share", "DOUBLE"),
            ],
            "SELECT\n  input_name,\n  measure,\n"
            "  CAST(measure / SUM(measure) OVER () AS DOUBLE) AS share\n"
            f'FROM __ref("{pack.name}")',
            tags=["marts", "executive"],
        )
    )


def _unit_test(project: Project, table: Table, columns: list[Col]) -> None:
    literal = {
        "VARCHAR": "'x'",
        "BIGINT": "1",
        "BOOLEAN": "true",
        "DOUBLE": "0.5",
        "TIMESTAMP": "CAST('2026-03-01 10:00:00' AS TIMESTAMP)",
        "DATE": "CAST('2026-03-01' AS DATE)",
    }
    staged = []
    for column in table.columns:
        value = "1234" if column.role == "amount" else literal[column.type]
        staged.append(f"    CAST({value} AS {column.type}) AS {column.name}")
    staged.insert(1, f"    '{table.instance.code}' AS instance_code")
    exponent = CURRENCY_EXPONENT[table.instance.currency]
    amount = next((c for c in columns if c.role == "amount"), None)
    check = (
        f"{amount.name} <> {1234 / 10**exponent!r}"
        if amount is not None
        else f"region_code <> '{table.instance.region}'"
    )
    body = (
        "TEST();\n\nWITH\n"
        f"__ref__{table.staging} AS (\n  SELECT\n" + ",\n".join(staged) + "\n),\n"
        f"__seed__currencies AS (\n  SELECT\n    '{table.instance.currency}' AS currency_code,\n"
        f"    {exponent} AS minor_unit_exponent\n),\n"
        f"__assert__converts_to_the_shared_shape AS (\n  SELECT *\n"
        f'  FROM __ref("{table.conformed}")\n  WHERE {check}\n)\nSELECT 1\n'
    )
    project.write(
        f"tests/unit/intermediate/{_STAGING_FOLDER[table.system]}/test_{table.conformed}.sql", body
    )


_JOBS: tuple[tuple[str, str, str, int], ...] = (
    ("reference_data_job", "Currencies and the instance register", "kind:seed", 2),
    ("partner_loads_job", "Pull each instance's main table from its partner API", "kind:loader", 4),
    ("storefront_staging_job", "Type every storefront table", "sql/models/staging/storefronts", 6),
    (
        "storefront_conformed_job",
        "Bring storefront tables to the shared shape",
        "sql/models/intermediate/storefronts",
        6,
    ),
    (
        "marketplace_job",
        "Marketplace partners, staged and conformed",
        "sql/models/staging/marketplaces sql/models/intermediate/marketplaces",
        4,
    ),
    (
        "fulfilment_job",
        "Carriers and warehouses, staged and conformed",
        "sql/models/staging/carriers sql/models/intermediate/carriers "
        "sql/models/staging/warehouses "
        "sql/models/intermediate/warehouses",
        6,
    ),
    (
        "retail_job",
        "Retail stores, staged and conformed",
        "sql/models/staging/stores sql/models/intermediate/stores",
        4,
    ),
    (
        "procurement_job",
        "Suppliers, staged and conformed",
        "sql/models/staging/suppliers sql/models/intermediate/suppliers",
        4,
    ),
    (
        "payments_job",
        "Payment gateways, staged and conformed",
        "sql/models/staging/payments sql/models/intermediate/payments",
        3,
    ),
    (
        "marketing_job",
        "Ad networks, messaging and affiliates, staged and conformed",
        "sql/models/staging/advertising sql/models/intermediate/advertising "
        "sql/models/staging/messaging "
        "sql/models/intermediate/messaging sql/models/staging/affiliates "
        "sql/models/intermediate/affiliates",
        4,
    ),
    (
        "support_job",
        "Support desks, staged and conformed",
        "sql/models/staging/support sql/models/intermediate/support",
        2,
    ),
    (
        "finance_job",
        "Ledgers, staged and conformed",
        "sql/models/staging/ledgers sql/models/intermediate/ledgers",
        4,
    ),
    (
        "wholesale_job",
        "Wholesale desks, staged and conformed",
        "sql/models/staging/wholesale sql/models/intermediate/wholesale",
        2,
    ),
    (
        "returns_job",
        "Returns portals, staged and conformed",
        "sql/models/staging/returns sql/models/intermediate/returns",
        2,
    ),
    (
        "catalogue_job",
        "The product catalogue, staged and conformed",
        "sql/models/staging/catalogue sql/models/intermediate/catalogue",
        2,
    ),
    (
        "history_job",
        "Keep every version of the tables with history",
        "sql/models/intermediate/history",
        4,
    ),
    ("facts_job", "Publish every fact table, with its audits", "sql/models/marts/facts", 6),
    ("instance_reports_job", "One overview per source instance", "sql/models/marts/instances", 4),
    (
        "system_reports_job",
        "Monthly reports and a summary per source system",
        "sql/models/marts/systems",
        4,
    ),
    ("regional_scorecards_job", "One scorecard per region", "sql/models/marts/regions", 2),
    ("executive_job", "KPIs, the board pack and its commentary", "sql/models/marts/executive", 1),
)


def _orchestration(project: Project) -> None:
    for name, description, select, concurrency in _JOBS:
        project.write(
            f"orchestration/jobs/{name}.toml",
            f'name = "{name}"\ndescription = "{description}"\nselect = "{select}"\n'
            'owner = "Data platform"\n\n'
            f"[settings]\nconcurrency = {concurrency}\n",
        )
    jobs = ",\n".join(f'  "{name}"' for name, *_ in _JOBS)
    project.write(
        "orchestration/job_groups/nightly_job_group.toml",
        'name = "nightly_job_group"\n'
        'description = "The nightly build: load, stage, conform, publish and report"\n'
        f'jobs = [\n{jobs},\n]\nowner = "Data platform"\n'
        'schedule = { cron = "0 2 * * *", timezone = "Europe/London", '
        'default_status = "paused" }\n',
    )


def _loaders(project: Project, loaded: list[Table]) -> None:
    specs = []
    for table in loaded:
        failing = table.instance == _nth(*FAILING_LOADER)
        cols = ", ".join(
            f'("{c.name}", "{c.role}", {_salt(c.name.split("_")[0])})' for c in table.columns
        )
        specs.append(
            f'    ("{table.source}", "{table.instance.code}", "{table.instance.currency}", '
            f"{failing}, ({cols},)),"
        )
    project.write(
        "python/nodes/loaders/partner_feeds/loaders.py",
        _LOADER_MODULE.replace("@@SPECS@@", "\n".join(specs)).replace("@@ROWS@@", str(LOADER_ROWS)),
    )


_LOADER_MODULE = '''"""One loader per instance: its main table, from the instance's partner API.

Generated by the DuckShop Scale generator. Each load waits DUCKSHOP_SCALE_LOADER_SECONDS (default
2) to stand in for the API round trips, so a nightly run lasts long enough to watch.
"""

import os
import time
from datetime import datetime, timedelta

from sqlbuild.factories import factory
from sqlbuild.loaders import loader

ROWS = @@ROWS@@
STATUSES = ("placed", "paid", "shipped", "delivered", "cancelled")
CODES = ("alpha", "bravo", "charlie", "delta", "echo", "foxtrot")
START = datetime(2026, 1, 1)
LOADED = datetime(2026, 3, 31)

# (source, instance, currency, failing, ((column, role, salt), ...))
SPECS = (
@@SPECS@@
)


def _value(role, salt, i, source, currency):
    if role == "key":
        return f"{source.removeprefix('raw_').replace('__', '-')}-{i}"
    if role == "ts":
        return START + timedelta(seconds=i * 53 + salt)
    if role == "loaded_at":
        return LOADED + timedelta(seconds=i)
    if role == "date":
        return (START + timedelta(days=(i + salt) % 365)).date()
    if role == "amount":
        return (i * 7919 + salt) % 250000
    if role in ("int", "qty", "array"):
        return 1 + (i + salt) % 9
    if role == "bool":
        return (i + salt) % 5 == 0
    if role == "rate":
        return ((i + salt) % 1000) / 1000.0
    if role == "currency":
        return currency
    if role == "status":
        return STATUSES[(i * 3 + salt) % 5]
    if role == "code":
        return CODES[(i + salt) % 6]
    return f"V{(i * 31 + salt) % 50000:06d}"


def _make(source, instance, currency, failing, columns):
    @loader(name=source, write_strategy="replace")
    def load(ctx):
        time.sleep(float(os.environ.get("DUCKSHOP_SCALE_LOADER_SECONDS", "2")))
        if failing:
            raise ConnectionError(
                f"partner API for {instance} answered 503 Service Unavailable on "
                "GET /v2/listings?page=14 after 3 attempts"
            )
        return [
            {name: _value(role, salt, i, source, currency) for name, role, salt in columns}
            for i in range(ROWS)
        ]

    return load


@factory
def partner_feeds() -> list[object]:
    return [_make(*spec) for spec in SPECS]
'''


def build() -> dict[str, str]:
    project = Project()
    all_tables = tables()
    _sources(project, all_tables)
    conformed_columns: dict[tuple[str, str], list[Col]] = {}
    by_instance: dict[str, list[Table]] = {}
    for table in all_tables:
        _staging(project, table)
        columns = _conformed(project, table)
        conformed_columns.setdefault((table.system, table.name), columns)
        by_instance.setdefault(table.instance.code, []).append(table)
    summaries: list[Model] = []
    for system in INSTANCE_LIMITS:
        monthly: list[Model] = []
        archetypes = ARCHETYPES[system][: TABLE_LIMITS.get(system, len(ARCHETYPES[system]))]
        for archetype in archetypes:
            members = [t for t in all_tables if t.system == system and t.name == archetype.table]
            columns = [
                c for c in conformed_columns[(system, archetype.table)] if c.name != "weight_class"
            ]
            union = _union(project, system, archetype.table, members, columns)
            _fact(project, union, system, members[0])
            if archetype.history:
                _history(project, union, system)
            daily = _daily(project, union, columns)
            if daily is not None:
                monthly.append(_monthly(project, daily, system))
        if monthly:
            summaries.append(_summary(project, system, monthly))
    overviews_by_region: dict[str, list[Model]] = {}
    for values in selected_instances().values():
        for instance in values:
            overview = _overview(project, instance, by_instance[instance.code])
            overviews_by_region.setdefault(instance.region, []).append(overview)
    scorecards = [
        _scorecard(project, region.code, overviews_by_region[region.code])
        for region in REGIONS
        if region.code in overviews_by_region
    ]
    _executive(project, scorecards, summaries)
    for system in INSTANCE_LIMITS:
        first = next(t for t in all_tables if t.system == system and not t.loaded)
        _unit_test(project, first, conformed_columns[(system, first.name)])
    _loaders(project, [t for t in all_tables if t.loaded])
    _orchestration(project)
    _static_files(project)
    return project.render()


def _static_files(project: Project) -> None:
    project.write("sqlbuild_project.toml", project_toml())
    project.write(
        ".gitignore", "sqlbuild_local.toml\ntarget/\nlogs/\n.sqlbuild/\n*.duckdb\n*.duckdb.wal\n"
    )
    rows = ["currency_code,minor_unit_exponent"]
    rows.extend(f"{code},{exponent}" for code, exponent in sorted(CURRENCY_EXPONENT.items()))
    project.write("sql/seeds/currencies.csv", "\n".join(rows) + "\n")
    register = ["instance_code,system,region_code,currency_code"]
    for system, values in selected_instances().items():
        register.extend(f"{i.code},{system},{i.region},{i.currency}" for i in values)
    project.write("sql/seeds/source_instances.csv", "\n".join(register) + "\n")
    project.write(
        "sql/seeds/seeds.yml",
        "seeds:\n"
        "  - name: currencies\n"
        "    description: ISO currencies with the number of decimal places in their minor unit\n"
        "    columns:\n"
        "      - name: currency_code\n"
        "        type: VARCHAR\n"
        "        audits:\n"
        "          - not_null\n"
        "          - unique\n"
        "      - name: minor_unit_exponent\n"
        "        type: BIGINT\n"
        "  - name: source_instances\n"
        "    description: Every integrated source instance with its region and currency\n"
        "    columns:\n"
        "      - name: instance_code\n"
        "        type: VARCHAR\n"
        "        audits:\n"
        "          - not_null\n"
        "          - unique\n"
        "      - name: system\n"
        "        type: VARCHAR\n"
        "      - name: region_code\n"
        "        type: VARCHAR\n"
        "      - name: currency_code\n"
        "        type: VARCHAR\n",
    )


def project_toml() -> str:
    return f'''# Generated by DuckShop Scale generator version {GENERATOR_VERSION}.
# Do not edit; change the generator in the sqlbuild repository instead.
name = "{PROJECT_NAME}"
adapter = "duckdb"
default_target = "dev"

[connections.warehouse]
database = "warehouse.duckdb"

[targets.dev]
connection = "warehouse"
schema = "nightly"

[settings]
default_audit_severity = "error"

[defaults]
materialized = "table"

[path_defaults.staging]
materialized = "view"
'''
