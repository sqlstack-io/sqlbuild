from dataclasses import dataclass


@dataclass(frozen=True)
class PrebuiltWheelsTestCase:
    description: str
    # Files the release commit writes on top of the built commit.
    changes: tuple[tuple[str, str], ...]
    # Files the release commit deletes.
    deletions: tuple[str, ...]
    # Moves from one path to another, applied before the changes.
    moves: tuple[tuple[str, str], ...]
    # 0 when the wheels may be reused, 1 when they must be built again.
    expected_return_code: int
    # Paths the check must name as ones wheels are built from.
    expected_rebuild_paths: tuple[str, ...]
