from dataclasses import dataclass


@dataclass(frozen=True)
class PreviewReadTestCase:
    description: str
    command: tuple[str, ...]
    expected_returncode: int
    expected_unbuilt: tuple[str, ...] | None
    expected_read_from: dict[str, object] | None
    expected_order_ids: tuple[int, ...] | None
    expected_sql_fragments: tuple[str, ...]
