from collections.abc import Callable
from contextlib import AbstractContextManager
from dataclasses import dataclass

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter


@dataclass(frozen=True)
class CreateRaceTestCase:
    """A statement whose first attempts fail with the errors a session that lost a race sees."""

    description: str
    adapter: Callable[[], BaseAdapter]
    statement: Callable[[BaseAdapter], str]
    errors: tuple[str, ...]
    expected_attempts: int
    expected_outcome: AbstractContextManager[object]
