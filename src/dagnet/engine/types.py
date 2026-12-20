"""The contracts between the dagnet engine and the product that hosts it."""

from __future__ import annotations

import queue
from collections.abc import Callable, Iterable, Set
from typing import Any, Protocol

from dagnet.engine.models import NodeCompletion


class NodeRunner[KeyT, ResultT](Protocol):
    """Runs one node of its kind on the slot the engine hands it, such as a connection."""

    def __call__(self, *, key: KeyT, slot: Any) -> ResultT: ...


class SlotRecovery(Protocol):
    """Keeps the host's slots usable: replaces a broken one and probes one a failure doubts."""

    def usable(self, connection: Any) -> Any: ...

    def check_before_reuse(self, connection: Any) -> None: ...


class ClaimGate(Protocol):
    """Write claims other runs hold: the nodes waiting for one, a wait, and a release."""

    def waiting(self) -> Iterable[str]: ...

    def wait(self) -> None: ...

    def release(self, node_keys: list[str]) -> None: ...


class SubworkItem(Protocol):
    """One piece of a coordinating node's work, run on its own slot, ordered by `index`."""

    @property
    def index(self) -> int: ...


class SubworkOutcome(Protocol):
    """The outcome of one piece of work; a failure stops the pieces not yet started."""

    @property
    def failure(self) -> object | None: ...


class EngineHost[KeyT, ResultT](Protocol):
    """What the engine asks the host product about its nodes and their results."""

    def holds(self, key: KeyT) -> bool:
        """Whether an earlier outcome holds `key` back, so it is skipped without running."""
        ...

    def pre_dispatch(self, key: KeyT) -> bool:
        """Whether `key` runs; the host records its own skip when it does not."""
        ...

    def record_skipped(self, key: KeyT) -> None:
        """Record that `key` was skipped without running."""
        ...

    def complete(self, *, key: KeyT, result: ResultT) -> None:
        """Record `key`'s result, end it with `DagEngine.mark_complete`, and release its claims."""
        ...

    def finish_partial(self, key: KeyT) -> None:
        """End `key`, which another running node finished early, such as a loaded source."""
        ...

    def scheduler_failure(
        self, *, step: str, error: Exception, key: KeyT | None = None
    ) -> BaseException:
        """The error that stops the run at `step`, after failing node `key` if it has no result."""
        ...

    def release_claims(self, keys: Iterable[KeyT]) -> None:
        """Give up the claims of `keys` and what they read, once nothing in the run needs them."""
        ...

    def termination_requested(self) -> bool:
        """Whether the host received a termination signal and must bound worker shutdown."""
        ...

    def settle_after_cancel(
        self,
        *,
        completions: queue.Queue[NodeCompletion[KeyT, ResultT]],
        in_flight: Set[KeyT],
        finish: Callable[[KeyT], None],
    ) -> bool:
        """After an interrupt, let cancellable nodes end in their grace; whether any still runs."""
        ...

    def completion_wait(self, *, in_flight: Set[KeyT], polling_claims: bool) -> float | None:
        """How long to wait for the next completion before checking claims and deadlines again."""
        ...
