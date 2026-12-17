"""The table properties a rebuilt copy of a live Databricks table would drop."""

from __future__ import annotations

_MANAGED_PROPERTY_PREFIXES: tuple[str, ...] = (
    "delta.feature.",
    "delta.rowTracking.",
    "delta.inCommitTimestamp",
    "io.unitycatalog.",
)
_MANAGED_PROPERTIES: frozenset[str] = frozenset(
    {
        "delta.minReaderVersion",
        "delta.minWriterVersion",
        "delta.columnMapping.maxColumnId",
        "delta.lastCommitTimestamp",
        "delta.lastUpdateVersion",
        "delta.parquet.format.version.afe.internal",
        "clusterByAuto",
        "clusteringColumns",
    }
)


def property_losses(*, live: dict[str, str], rebuilt: dict[str, str]) -> tuple[str, ...]:
    """Each user-set live table property that the copy lacks or sets differently."""

    return tuple(
        f"table property '{name}' = '{value}'"
        for name, value in sorted(live.items())
        if not _managed(name) and rebuilt.get(name) != value
    )


def name_parts(qualified: str) -> tuple[str | None, str, str]:
    """The catalog, schema and table of a backtick-quoted two- or three-part name."""

    catalog: list[str]
    schema: str
    table: str
    *catalog, schema, table = qualified.strip("`").split("`.`")
    return (catalog[0] if catalog else None), schema, table


def _managed(name: str) -> bool:
    return name in _MANAGED_PROPERTIES or name.startswith(_MANAGED_PROPERTY_PREFIXES)
