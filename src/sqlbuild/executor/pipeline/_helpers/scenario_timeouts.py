"""Per-scenario time limits."""

from __future__ import annotations

from sqlbuild._native import CompiledSqlScenario, execution_limit_seconds
from sqlbuild.runtime.execution_limits.models import ItemTimeoutPolicy, RunItemTimeouts

_TIMEOUT_KEY: str = "timeout"


def scenario_timeout(
    *, scenario: CompiledSqlScenario, timeouts: RunItemTimeouts | None
) -> ItemTimeoutPolicy | None:
    """The CLI limit, else the SCENARIO() timeout, else the target's or project's."""

    declared: object = scenario.scenario_file.header_values.get(_TIMEOUT_KEY)
    text: str | None = declared if isinstance(declared, str) else None
    location: str = scenario.source_path.as_posix() if scenario.source_path else scenario.name
    return (timeouts or RunItemTimeouts()).resolve(
        declared=text,
        declared_seconds=None if text is None else execution_limit_seconds(text),
        declared_source=f"SCENARIO() timeout in {location}",
    )
