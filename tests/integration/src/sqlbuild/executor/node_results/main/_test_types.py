from dataclasses import dataclass


@dataclass(frozen=True)
class NodeResultReadWriteIntegrationTestCase:
    description: str
    expected_payload: dict[str, object]
    expected_metadata: dict[str, object]


@dataclass(frozen=True)
class EarlierNodeResultLocationIntegrationTestCase:
    """A result left in an earlier location, results in the store's own, and which one is read."""

    description: str
    earlier_schema: str
    schema_preserved: bool
    new_run_ids: tuple[str, ...]
    expected_run_id: str | None


@dataclass(frozen=True)
class NewestNodeResultIntegrationTestCase:
    """An older result in the store's own schema, a later one elsewhere, and the run read back."""

    description: str
    own_schema: str
    other_schema: str
    read_also: tuple[tuple[str | None, str | None], ...]
    expected_run_id: str
