"""A serving location that the server refuses work after a restart says why once, recovers at its
next check-in, and is no problem within the grace period."""

import json
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import PUBLISHABLE_FILES
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    SnapshotApi,
    WorkRefusalRestartTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_query,
    location_process,
    restartable_control,
    wait_for_generation,
    wait_for_log_count,
    wait_for_work_recovery,
    work_check_ins,
    work_refusals,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_read,
    provision_person,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

_REASON: str = "unregistered_instance"


@pytest.mark.parametrize(
    "test_case",
    [
        WorkRefusalRestartTestCase(
            "restart that forgets the location's process",
            forget_instance=True,
            expected_refusals=1,
        ),
        WorkRefusalRestartTestCase("plain restart", forget_instance=False, expected_refusals=0),
    ],
    ids=lambda case: case.description,
)
def test_given_a_serving_location_when_the_server_restarts_then_each_refusal_is_logged_once_and_recovers_without_a_problem(
    test_case: WorkRefusalRestartTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + f"\n[connections.local]\ndatabase = {json.dumps(str(tmp_path / 'warehouse.db'))}\n"
            + '\n[targets.development]\nschema = "main"\n',
        },
    )
    with restartable_control(
        tmp_path / "control", server_arguments=("--password-origin", "https://control.example.com")
    ) as control:
        api: SnapshotApi = control.api
        admin: tuple[str, str] = person_login(
            api, provision_person(tmp_path / "control", "create-user", "orders-admin")["name"]
        )
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        monkeypatch.setenv("SQLBUILD_CONTROL_DATABASE_URL", "unsupported://must-not-open")
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location-worker",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            "development",
        ]
        log: Path = tmp_path / "location.log"
        with location_process(arguments, log, tmp_path / "publications.jsonl") as process:
            _ = wait_for_generation(api, "development", 1, process, log)
            mark: int = len(log.read_text())
            before: list[tuple[Any, ...]] = work_check_ins(control.database, api.location_id)
            control.restart(
                lambda: (
                    test_case.forget_instance
                    and control_query(
                        control.database,
                        "DELETE FROM sqb_location_instances WHERE location_id=? RETURNING instance_id",
                        api.location_id,
                    )
                )
            )
            _ = wait_for_log_count(process, log, _REASON, test_case.expected_refusals)
            health: dict[str, Any] = person_read(
                api,
                f"/api/control/locations/{api.location_id}/targets/development/health",
                session=admin,
            )
            assert health["verdict"]["fact"] != "work_refused", health["verdict"]
            logged: str = wait_for_work_recovery(
                process, (control.database, api.location_id, before), (log, mark)
            )
            refusals: list[str] = work_refusals(logged)
            refused: list[tuple[Any, ...]] = control_query(
                control.database,
                "SELECT event_id FROM sqb_security_audit WHERE action='location.work_refused'",
            )
            assert (len(refusals), all(_REASON in line for line in refusals), bool(refused)) == (
                test_case.expected_refusals,
                True,
                test_case.expected_refusals > 0,
            ), logged
