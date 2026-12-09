"""A build puts the user's own query_tag on each node's statements: flag, then model, then job."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from sqlbuild.adapter.contract.classes.observed_connection import ObservedConnection
from sqlbuild.runtime.observability.query_tags.main.statement_tags import statement_tags
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    BigQueryQueryTagCompileTestCase,
    UserQueryTagTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    main,
    write_memory_shop_project,
)

_JOB: str = (
    'name = "orders_job"\ndescription = "Runs orders."\nselect = "orders"\n\n'
    '[settings]\nquery_tag = "{tag}"\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        UserQueryTagTestCase(
            description="a model's own query_tag names only its statements",
            model_tags={"orders": "finance"},
            job_tag=None,
            argv=("build",),
            expected_users={"orders": "finance", "order_events": None},
        ),
        UserQueryTagTestCase(
            description="--query-tag replaces the model's text on every node",
            model_tags={"orders": "finance"},
            job_tag=None,
            argv=("build", "--query-tag", "nightly"),
            expected_users={"orders": "nightly", "order_events": "nightly"},
        ),
        UserQueryTagTestCase(
            description="a job's [settings] query_tag names the nodes it selects",
            model_tags={},
            job_tag="loads",
            argv=("build", "--select", "job:orders_job"),
            expected_users={"orders": "loads"},
        ),
        UserQueryTagTestCase(
            description="the model's own query_tag wins over its job's",
            model_tags={"orders": "finance"},
            job_tag="loads",
            argv=("build", "--select", "job:orders_job"),
            expected_users={"orders": "finance"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_query_tags_when_building_then_each_node_names_the_winning_text(
    test_case: UserQueryTagTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_memory_shop_project(
        project_dir=tmp_path, connection_toml=f'database = "{tmp_path / "shop.duckdb"}"\n'
    )
    for model, tag in test_case.model_tags.items():
        path: Path = tmp_path / "sql" / "models" / f"{model}.sql"
        path.write_text(path.read_text().replace("MODEL (", f"MODEL (query_tag '{tag}', ", 1))
    jobs: Path = tmp_path / "orchestration" / "jobs"
    jobs.mkdir(parents=True)
    (jobs / "orders_job.toml").write_text(_JOB.format(tag=test_case.job_tag or "unused"))
    seen: dict[str, set[str | int | None]] = {}
    execute: Any = ObservedConnection.execute

    def recording_execute(self: ObservedConnection, sql: str, *args: Any, **kwargs: Any) -> Any:
        tags: dict[str, str | int] = statement_tags()
        seen.setdefault(str(tags.get("resource_name")), set()).add(tags.get("user"))
        return execute(self, sql, *args, **kwargs)

    monkeypatch.setattr(ObservedConnection, "execute", recording_execute)

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.argv])

    assert exit_code == 0, "".join(capsys.readouterr())
    assert {model: seen.get(model) for model in test_case.expected_users} == {
        model: {user} for model, user in test_case.expected_users.items()
    }


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryQueryTagCompileTestCase(
            description="a BigQuery label value compiles",
            query_tag="finance-team",
            expected_exit_code=0,
            expected_fragments=(),
        ),
        BigQueryQueryTagCompileTestCase(
            description="uppercase and spaces fail naming BigQuery's label rule",
            query_tag="Finance Team",
            expected_exit_code=1,
            expected_fragments=(
                "C262",
                "is not a BigQuery label value; use lowercase letters a-z, digits, `_` and `-`",
            ),
        ),
        BigQueryQueryTagCompileTestCase(
            description="a non-ASCII lowercase letter fails instead of being rewritten",
            query_tag="café",
            expected_exit_code=1,
            expected_fragments=("C262", "is not a BigQuery label value"),
        ),
        BigQueryQueryTagCompileTestCase(
            description="64 characters fail naming BigQuery's 63-character limit",
            query_tag="x" * 64,
            expected_exit_code=1,
            expected_fragments=("C262", "a BigQuery label value holds at most 63"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bigquery_target_when_compiling_a_query_tag_then_label_rules_are_enforced(
    test_case: BigQueryQueryTagCompileTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    (tmp_path / "sqlbuild_project.toml").write_text(
        'name = "orders"\nadapter = "bigquery"\n', encoding="utf-8"
    )
    model: Path = tmp_path / "sql" / "models" / "orders.sql"
    model.parent.mkdir(parents=True)
    model.write_text(
        f"MODEL (description 'Orders.', database warehouse, schema analytics, "
        f"query_tag '{test_case.query_tag}');\nSELECT 1 AS order_id\n",
        encoding="utf-8",
    )

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", "compile"])

    output: str = "".join(capsys.readouterr())
    assert exit_code == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
