"""What replacing a live Databricks table with a rebuilt copy would drop: its column masks, its
row filter, and the table properties set on it that the copy does not have."""

from __future__ import annotations

_MANAGED_PROPERTY_PREFIXES: tuple[str, ...] = (
    "delta.feature.",
    "delta.checkpoint",
    "delta.parquet.",
    "delta.rowTracking.",
    "delta.inCommitTimestamp",
    "io.unitycatalog.",
)
_MANAGED_PROPERTIES: frozenset[str] = frozenset(
    {
        "delta.minReaderVersion",
        "delta.minWriterVersion",
        "delta.enableRowTracking",
        "delta.enableInCommitTimestamps",
        "delta.columnMapping.maxColumnId",
        "delta.lastCommitTimestamp",
        "delta.lastUpdateVersion",
        "clusterByAuto",
        "clusteringColumns",
    }
)


def property_losses(*, live: dict[str, str], rebuilt: dict[str, str]) -> tuple[str, ...]:
    """Each property set on the live table that the copy lacks or sets differently, skipping the
    ones Delta and Unity Catalog manage for every new table."""

    return tuple(
        f"table property '{name}' = '{value}'"
        for name, value in sorted(live.items())
        if not _managed(name) and rebuilt.get(name) != value
    )


def name_parts(qualified: str) -> tuple[str | None, str, str]:
    """The catalog, schema and table of a backtick-quoted two- or three-part name."""

    parts: list[str] = qualified.strip("`").split("`.`")
    if len(parts) == 2:
        return None, parts[0], parts[1]
    return parts[0], parts[1], parts[2]


def _managed(name: str) -> bool:
    return name in _MANAGED_PROPERTIES or name.startswith(_MANAGED_PROPERTY_PREFIXES)
