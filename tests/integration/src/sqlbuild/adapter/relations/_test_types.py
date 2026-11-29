from dataclasses import dataclass


@dataclass(frozen=True)
class PerBuildCatalogReadTestCase:
    """An adapter rebuilding project sizes of tables and the catalog queries each build sends."""

    description: str
    adapter_name: str
    sizes: tuple[int, ...]
    expected_reads: tuple[dict[str, int], ...]


@dataclass(frozen=True)
class MissingRelationColumnsTestCase:
    """An adapter reading the columns of a relation dropped outside the build."""

    description: str
    adapter_name: str
    expected_error: str
