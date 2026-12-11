"""Every statement a real CLI invocation sends names its command, target and run."""

from __future__ import annotations

import itertools
import threading
from pathlib import Path
from typing import Any

import pytest

from sqlbuild.adapter.contract.classes.observed_connection import ObservedConnection
from sqlbuild.runtime.query_tags.main.statement_tags import statement_tags
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    InvocationQueryTagsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    main,
    write_memory_shop_project,
)

# How much of each statement's SQL a failure shows.
_SQL_SHOWN: int = 200


@pytest.mark.parametrize(
    "test_case",
    [
        InvocationQueryTagsTestCase(
            description="a concurrent build names the command, target and each model",
            argv=("build", "--target", "dev", "--concurrency", "4"),
            expected_invocation_tags={"app": "sqlbuild", "command": "build", "target": "dev"},
            expected_resources=frozenset(
                {"orders", "order_events", "order_customers", "order_regions", "order_totals"}
            ),
        ),
        InvocationQueryTagsTestCase(
            description="a build without --target names the project's default target",
            argv=("build",),
            expected_invocation_tags={"app": "sqlbuild", "command": "build", "target": "dev"},
            expected_resources=frozenset({"orders", "order_totals"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cli_invocation_when_it_runs_statements_then_each_names_command_target_and_run(
    test_case: InvocationQueryTagsTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_memory_shop_project(
        project_dir=tmp_path, connection_toml=f'database = "{tmp_path / "shop.duckdb"}"\n'
    )
    sent: list[tuple[dict[str, str | int], str, str]] = []
    execute: Any = ObservedConnection.execute

    def recording_execute(self: ObservedConnection, sql: str, *args: Any, **kwargs: Any) -> Any:
        sent.append((statement_tags(), sql[:_SQL_SHOWN], threading.current_thread().name))
        return execute(self, sql, *args, **kwargs)

    monkeypatch.setattr(ObservedConnection, "execute", recording_execute)

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.argv])

    assert exit_code == 0, "".join(capsys.readouterr())
    seen: list[dict[str, str | int]] = [tags for tags, _, _ in sent]
    untagged: list[str] = [
        f"{thread}: {statement!r} had {tags}"
        for tags, statement, thread in itertools.filterfalse(
            lambda entry: entry[0].items() >= test_case.expected_invocation_tags.items(), sent
        )
    ]
    assert seen
    assert untagged == [], (
        f"statements without {test_case.expected_invocation_tags}:\n" + "\n".join(untagged)
    )
    assert len({tags.get("invocation_id") for tags in seen} - {None}) == 1
    assert all(tags.get("invocation_id") for tags in seen)
    assert all("run_id" in tags or "resource_name" not in tags for tags in seen)
    assert test_case.expected_resources <= {str(tags.get("resource_name")) for tags in seen}
