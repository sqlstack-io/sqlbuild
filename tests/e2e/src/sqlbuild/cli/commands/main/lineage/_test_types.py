from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class LineageCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_node_ids: tuple[str, ...]
    expected_edge_ids: tuple[str, ...]


@dataclass(frozen=True)
class LineageCacheCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_node_id: str


@dataclass(frozen=True)
class ColumnLineageCacheCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_source_resource: str


@dataclass(frozen=True)
class LineageErrorCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DiamondLineageTreeCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_expanded_names: tuple[str, ...]
    expected_max_lines: int


@dataclass(frozen=True)
class SharedSelectorCliTestCase:
    description: str
    selector: str
    expected_node_ids: tuple[str, ...]
    expected_selected_models: int
    expected_selected_functions: int


@dataclass(frozen=True)
class SharedSelectorErrorCliTestCase:
    description: str
    selector: str
    expected_fragment: str


@dataclass(frozen=True)
class RichColumnTraceCliTestCase:
    description: str
    target: str
    expected_trace: tuple[tuple[str, str, str, str], ...]


@dataclass(frozen=True)
class LineageModeParityCliTestCase:
    """One cast column whose upstream edges fast and rich lineage must label the same way."""

    description: str
    target: str
    expected_transforms: tuple[str, ...]


@dataclass(frozen=True)
class SemanticUsesCliTestCase:
    """One model whose direct column uses `sqb lineage --include-uses` lists."""

    description: str
    model: str
    expected_uses: tuple[tuple[str, str, str], ...]
