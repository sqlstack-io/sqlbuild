"""Guard the work a location does to preview a `--changed` build of the 10K-model DuckShop project.

The location plans from the server's synced copy of a warehouse that built the project: about 13K
relations, a fingerprint and `--changed` history per built model, written by
`benchmarks/duckshop-10k/synced_state.py` with the hashes the planner computes for the project, so
only the edited models and what reads them run. The guard counts work, never time: the entries a
warm preview builds, its catalog lookups and fingerprint reads in the synced copy, and that a kept
plan comes back as it was. A lookup per model over those 10K models or 13K relations shows here
first, whatever the machine's load.

Each case also plans the project live, as `sqb plan` does, against an offline Snowflake warehouse
holding the same synced catalog, a few sources carrying an undeclared column. It bounds the entries
built, the models analysed again against inspected source columns, the warehouse statements sent
and cursor batching.

It runs in the 10,000-model cell of the dense compile job, after the compile guards.
"""

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import PreviewPerformanceTestCase
from tests.e2e.src.sqlbuild.cli.commands.main.plan.helpers import (
    DUCKSHOP_10K_GENERATOR,
    DUCKSHOP_10K_SETUP_SECONDS,
    DUCKSHOP_10K_TARGET,
    PREVIEW_DONE,
    LivePlan,
    live_plan,
    mirror_synced_state,
    published_keys,
    served_duckshop_location,
    timed_plan,
    wait_for_log_count,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_request,
    provision_person,
)

#: Cursor reads one batched statement answers.
_CURSOR_BATCH_SIZE: int = 50
#: The work a plan reports in its `timings.work`, by the planner's stage names.
_PLAN_MODEL_ENTRIES: str = "plan_model_entries"
_SYNCED_CATALOG_LOOKUPS: str = "synced_catalog_lookups"
_SYNCED_FINGERPRINT_READS: str = "synced_fingerprint_reads"
_SCOPE_EDGE_PROJECTIONS: str = "scope_edge_projections"


@pytest.mark.performance
@pytest.mark.preview_performance
@pytest.mark.parametrize(
    "test_case",
    (
        PreviewPerformanceTestCase(
            description="every model built, one in a hundred edited since",
            built_share=1.0,
            expected_unbuilt=(0, 0),
            expected_definition_changes=(40, 200),
            expected_fingerprint_reads=1,
            expected_source_rebinding=(25, 150),
            expected_max_warehouse_statements=1_150,
        ),
        PreviewPerformanceTestCase(
            description="one model in twenty never built",
            built_share=0.95,
            expected_unbuilt=(300, 700),
            expected_definition_changes=(40, 200),
            expected_fingerprint_reads=1,
            expected_source_rebinding=(25, 150),
            expected_max_warehouse_statements=1_150,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_synced_10k_model_warehouse_when_previewing_a_changed_build_then_the_warm_preview_does_bounded_work(
    test_case: PreviewPerformanceTestCase,
    duckshop_10k: tuple[Path, Path, Path],
    tmp_path: Path,
) -> None:
    project, capture, published = duckshop_10k
    batches_path: Path = tmp_path / "synced_state.json"
    written: subprocess.CompletedProcess[str] = subprocess.run(
        (
            sys.executable,
            str(DUCKSHOP_10K_GENERATOR / "synced_state.py"),
            str(published),
            str(capture),
            str(batches_path),
            "--built-share",
            str(test_case.built_share),
        ),
        capture_output=True,
        text=True,
        check=False,
        timeout=DUCKSHOP_10K_SETUP_SECONDS,
    )
    assert written.returncode == 0, written.stdout + written.stderr
    batches: dict[str, list[dict[str, Any]]] = json.loads(batches_path.read_text())
    with served_duckshop_location(tmp_path / "served", project) as served:
        mirror_synced_state(served, batches)
        selection: list[str] = published_keys(served.control)
        cold, _ = timed_plan(served, selection, {"changed": True})
        warm, document = timed_plan(served, selection, {"changed": True}, fresh=True)
        reused_seconds, reused = timed_plan(served, selection, {"changed": True})
        _ = wait_for_log_count(served, PREVIEW_DONE, 3, 60.0)
        admin: dict[str, Any] = provision_person(
            served.control.parents[1], "create-user", "plan-admin"
        )
        session: tuple[str, str] = person_login(served.api, admin["name"])
        scope: dict[str, Any] = {
            "location_id": served.api.location_id,
            "target": DUCKSHOP_10K_TARGET,
        }
        check: dict[str, Any] = person_request(
            served.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": ["build", "--changed"], "priority": 0},
            session=session,
        )
    live: LivePlan = live_plan(project, batches["catalog"])
    reasons: list[str] = [run["reason"] for run in document["changed"]["runs"]]
    unbuilt: int = reasons.count("relation missing")
    definition_changes: int = sum(
        reason.startswith(("definition changed", "planner change")) for reason in reasons
    )
    warm_work: dict[str, int] = document.get("timings", {}).get("work", {})
    print(
        f"duckshop 10k preview ({test_case.description}): cold={cold:.2f}s warm={warm:.2f}s "
        f"publish={served.published_seconds:.2f}s reused={reused_seconds:.2f}s "
        f"runs={len(reasons)} unbuilt={unbuilt} "
        f"definition_changes={definition_changes} models={len(document['models'])} "
        f"live={live.seconds:.2f}s live_entries={live.model_entries} "
        f"live_entries_built={live.entries_built} rebinding={live.source_rebinding_analyses} "
        f"cursor_relations={live.cursor_relations} cursor_statements={live.cursor_statements} "
        f"warehouse_statements={live.warehouse_statements} warm_work={json.dumps(warm_work)} "
        f"warm_steps={json.dumps(document.get('timings', {}).get('steps'))}",
        flush=True,
    )
    assert document.get("error") is None and len(document["models"]) >= 10_000
    assert check["error"] is None
    assert test_case.expected_unbuilt[0] <= unbuilt <= test_case.expected_unbuilt[1], (
        "the synced state builds what the case says"
    )
    assert (
        test_case.expected_definition_changes[0]
        <= definition_changes
        <= test_case.expected_definition_changes[1]
    ), "only the edited models changed definition: the synced hashes match the planner's"
    assert "audits changed" not in reasons, (
        "a model whose recorded build passed its current audits doesn't run again for them"
    )
    assert warm_work[_PLAN_MODEL_ENTRIES] == len(document["models"]), (
        "a warm preview builds each selected model's entry once"
    )
    assert 1 <= warm_work[_SYNCED_CATALOG_LOOKUPS] <= len(batches["catalog"]), (
        "a warm preview reads the synced catalog, about once per relation, not once per model"
    )
    assert warm_work[_SYNCED_FINGERPRINT_READS] == test_case.expected_fingerprint_reads, (
        "a warm preview reads the synced fingerprints once per state schema, not per model"
    )
    assert warm_work[_SCOPE_EDGE_PROJECTIONS] == 2, (
        "a warm preview builds its scope's upstream and downstream edges once each, however many steps read them"
    )
    assert reused["timings"]["reused_from"] and reused == document | {
        "timings": document["timings"] | {"reused_from": reused["timings"]["reused_from"]}
    }, "the same request again returns the plan the location kept, without planning again"
    assert live.model_entries >= 10_000
    assert live.entries_built == live.model_entries, "a live plan builds each model's entry once"
    assert (
        test_case.expected_source_rebinding[0]
        <= live.source_rebinding_analyses
        <= test_case.expected_source_rebinding[1]
    ), "only models whose result a source's new or changed columns can change are analysed again"
    assert live.cursor_statements == -(-live.cursor_relations // _CURSOR_BATCH_SIZE), (
        "cursor bounds are read in full batches"
    )
    assert live.warehouse_statements <= test_case.expected_max_warehouse_statements
