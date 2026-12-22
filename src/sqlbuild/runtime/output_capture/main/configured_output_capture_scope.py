"""Tee the process streams of one CLI command into configured command-output sinks."""

from __future__ import annotations

from collections.abc import Callable, Iterator
from contextlib import contextmanager

from dagnet.runtime.observability.models import ExecutionIdentity
from dagnet.runtime.output_capture.main.configured_output_capture_scope import (
    configured_output_capture_scope as _capture,
)
from dagnet.runtime.output_capture.models import OutputCaptureContext
from dagnet.runtime.output_capture.types import (
    CommandOutputBatchExporter,
)

from sqlbuild._native import (
    OutputCaptureDispatcher,
    current_output_capture_context,
    invocation_context_from_environment,
)


@contextmanager
def configured_output_capture_scope(
    *,
    exporter_scope: CommandOutputBatchExporter | None,
    identity: ExecutionIdentity,
    failure_callback: Callable[[BaseException], object] | None = None,
) -> Iterator[None]:
    """Tee command streams through the configured command-output provider session."""

    if exporter_scope is None:
        yield
        return
    context: OutputCaptureContext | None = current_output_capture_context()
    if context is None:
        try:
            context = OutputCaptureContext(external_context=invocation_context_from_environment())
        except BaseException as error:
            if failure_callback is not None:
                try:
                    _ = failure_callback(error)
                except BaseException:
                    pass
            yield
            return
    with _capture(
        exporter_scope=exporter_scope,
        identity=identity,
        context=context,
        failure_callback=failure_callback,
        dispatcher_factory=OutputCaptureDispatcher,
    ):
        yield
