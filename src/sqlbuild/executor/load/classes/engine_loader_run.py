"""One `@loader` on SQLLoad's engine: what it loads, how the engine calls it, and its skip."""

from __future__ import annotations

import asyncio
import json
from collections.abc import Callable, Iterable, Iterator, Mapping
from typing import Any, cast

from sqlload_api import Context, Job, _host

from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load.exceptions import LoaderSkippedError
from sqlbuild.executor.load.models import EngineLoaderInputs, LoaderResult, LoaderSkipResult


class EngineLoaderRun:
    """The run `run_sqlload_loader` loads, and the table function its Python host calls."""

    def __init__(
        self,
        *,
        inputs: EngineLoaderInputs,
        start: Callable[[Mapping[str, Any]], tuple[Context, object]],
    ) -> None:
        self.name: str = inputs.name
        self.project: str = inputs.project
        self.source: str = inputs.source
        self.reload: bool = inputs.reload
        self.rebuild_allowed: bool = inputs.rebuild_allowed
        self.start_cursor_ts: str | None = inputs.window.start_ts
        self.end_cursor_ts: str | None = inputs.window.end_ts
        self.start_cursor_int: str | None = inputs.window.start_int
        self.end_cursor_int: str | None = inputs.window.end_int
        self.start_cursor: str | None = inputs.window.start
        self.end_cursor: str | None = inputs.window.end
        self._start: Callable[[Mapping[str, Any]], tuple[Context, object]] = start
        self.context: Context | None = None
        self.skipped: LoaderSkipResult | None = None
        self.read_error: BaseException | None = None

    def table_items(self, request: str) -> Iterator[Any]:
        """The items the loader returns or yields for the engine's read `request`."""

        try:
            items: Iterator[Any] = self._started_items(request)
        except LoaderSkippedError:
            raise
        except (Exception, asyncio.CancelledError) as error:
            self.read_error = error
            raise
        return self._reading(items)

    def _started_items(self, request: str) -> Iterator[Any]:
        context, returned = self._start(json.loads(request))
        self.context = context
        if isinstance(returned, LoaderSkipResult):
            self.skipped = returned
            raise LoaderSkippedError(returned.reason)
        if isinstance(returned, LoaderResult):
            raise ExecutorInputError(
                f"Loader '{self.name}' returned ctx.result(...); a loader with a write strategy "
                "returns or yields rows, or returns ctx.skip(...)"
            )
        if returned is None:
            raise ExecutorInputError(
                f"Loader '{self.name}' defines write_strategy but returned no rows; "
                "return an empty list to load none"
            )
        if isinstance(returned, Job):
            return iter([returned])
        return iter(cast(Iterable[Any], returned))

    def _reading(self, items: Iterator[Any]) -> Iterator[Any]:
        """`items`, keeping the error the loader raised while yielding them as its read error."""

        try:
            yield from items
        except (Exception, asyncio.CancelledError) as error:
            self.read_error = error
            raise

    def current_state(self) -> str | None:
        """The logged position the rows crossing now commit with."""

        return _host.current_state(self.context)

    def final_state(self) -> str | None:
        """The position the loader left in `ctx.state`, once it finished."""

        return _host.final_state(self.context)
