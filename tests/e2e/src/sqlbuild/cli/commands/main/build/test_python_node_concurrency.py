"""Independent Python assets in a build run beside each other, up to the build's `concurrency`.

The root they share is a Python asset, so they run before the SQL build, or a SQL model, so they
run beside it once the model is built.
"""

import re
import sqlite3
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import PythonFanOutBuildTestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_EXPORTS: tuple[str, ...] = ("export_1", "export_2", "export_3", "export_4")
_SLEEP_SECONDS: float = 1.0
_PROJECT: str = (
    'name = "shop"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n\n'
    '[targets.dev]\nschema = "main"\n'
)
_TIMELINE: str = (
    "import threading\nimport time\nfrom pathlib import Path\n\n"
    "_lock = threading.Lock()\n\n\n"
    "def mark(name: str, event: str) -> None:\n"
    "    with _lock, (Path(__file__).parents[2] / 'timeline.txt').open('a') as timeline:\n"
    "        timeline.write(f'{name} {event} {time.monotonic()}\\n')\n"
)


def _export(name: str, *, reads_model: bool) -> str:
    return (
        "import time\n"
        "from python.nodes.timeline import mark\n"
        + (
            "from sqlbuild.refs import model\n"
            if reads_model
            else "from python.nodes.orders.asset import load_orders\n"
        )
        + "from sqlbuild.assets import asset\n\n\n"
        + (
            '@asset(depends_on=model("orders"))\n'
            if reads_model
            else "@asset(depends_on=[load_orders])\n"
        )
        + f"def {name}(ctx):\n"
        f'    """Export orders as {name}."""\n'
        f'    mark("{name}", "start")\n'
        f"    time.sleep({_SLEEP_SECONDS})\n"
        f'    ctx.log.info("exporting {name}")\n'
        f"    ctx.query(\"SELECT '{name}' AS exporter\")\n"
        f'    mark("{name}", "end")\n'
    )


_PYTHON_ROOT: dict[str, str] = {
    "python/nodes/orders/asset.py": (
        "from python.nodes.timeline import mark\n"
        "from sqlbuild.assets import asset\n\n\n"
        "@asset()\n"
        "def load_orders(ctx):\n"
        '    """Load the orders every export reads."""\n'
        '    mark("orders", "start")\n'
        '    mark("orders", "end")\n'
    ),
}
_SQL_ROOT: dict[str, str] = {
    "sql/models/orders.sql": (
        "MODEL (description 'The orders every export reads.', materialized table);\n"
        "SELECT 1 AS order_id\n"
    ),
}


_NOTIFY: dict[str, str] = {
    "python/nodes/exports/notify/asset.py": (
        "from python.nodes.exports.export_1.asset import export_1\n"
        "from python.nodes.timeline import mark\n"
        "from sqlbuild.assets import asset\n\n\n"
        "@asset(depends_on=[export_1])\n"
        "def notify_export_1(ctx):\n"
        '    """Tell the shop the first export finished."""\n'
        '    mark("notify_export_1", "start")\n'
        '    mark("notify_export_1", "end")\n'
    ),
}


def _files(*, reads_model: bool) -> dict[str, str]:
    return {
        "sqlbuild_project.toml": _PROJECT,
        "python/nodes/timeline.py": _TIMELINE,
        **(_SQL_ROOT if reads_model else _PYTHON_ROOT),
        **{
            f"python/nodes/exports/{name}/asset.py": _export(name, reads_model=reads_model)
            for name in _EXPORTS
        },
        **_NOTIFY,
    }


def _intervals(timeline: str) -> dict[str, tuple[float, float]]:
    """Each node's start and end, from the lines its function wrote."""

    marks: dict[tuple[str, str], float] = {}
    for line in timeline.splitlines():
        name, event, at = line.split()
        marks[(name, event)] = float(at)
    names: set[str] = {name for name, _ in marks}
    return {name: (marks[(name, "start")], marks[(name, "end")]) for name in names}


def _recalled_exporters(project_dir: Path) -> list[tuple[str, str]]:
    """Each recalled export statement's node, with the export its SQL names."""

    with sqlite3.connect(project_dir / "logs" / "recall.sqlite3") as store:
        rows: list[tuple[str, bytes]] = store.execute(
            "SELECT s.resource_id, a.content FROM statements AS s "
            "JOIN artifacts AS a ON a.statement_id = s.statement_id "
            "WHERE a.content LIKE '%AS exporter'"
        ).fetchall()
    exporters: list[tuple[str, str]] = []
    for resource_id, content in rows:
        named: re.Match[str] | None = re.search(r"'(\w+)' AS exporter", bytes(content).decode())
        assert named is not None, content
        exporters.append((resource_id, f"asset:{named.group(1)}"))
    return sorted(exporters)


def _most_at_once(intervals: dict[str, tuple[float, float]]) -> int:
    """The most nodes running at one moment; one that ends as another starts does not overlap."""

    events: list[tuple[float, int]] = sorted(
        [(start, 1) for start, _ in intervals.values()]
        + [(end, -1) for _, end in intervals.values()]
    )
    running: int = 0
    most: int = 0
    for _, change in events:
        running += change
        most = max(most, running)
    return most


_FAN_OUT_CASES: list[PythonFanOutBuildTestCase] = [
    PythonFanOutBuildTestCase(
        description="concurrency 4 runs all four exports at once",
        concurrency=4,
        expected_most_at_once=4,
        expected_fan_out_at_most_seconds=2 * _SLEEP_SECONDS,
    ),
    PythonFanOutBuildTestCase(
        description="concurrency 2 runs at most two exports at once",
        concurrency=2,
        expected_most_at_once=2,
        expected_fan_out_at_most_seconds=3 * _SLEEP_SECONDS,
    ),
    PythonFanOutBuildTestCase(
        description="concurrency 1 runs the exports one after another",
        concurrency=1,
        expected_most_at_once=1,
        expected_fan_out_at_most_seconds=len(_EXPORTS) * _SLEEP_SECONDS * 2,
    ),
]


def _assert_fan_out(
    *, tmp_path: Path, test_case: PythonFanOutBuildTestCase, reads_model: bool
) -> dict[str, tuple[float, float]]:
    """Build the fan-out, check how its exports ran, and return each node's start and end."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="shop", repo_files=_files(reads_model=reads_model)
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--concurrency", str(test_case.concurrency)),
        project_dir=project_dir,
    )
    output: str = result.stdout + result.stderr
    assert result.returncode == 0, output
    intervals: dict[str, tuple[float, float]] = _intervals(
        (project_dir / "timeline.txt").read_text()
    )
    exports: list[tuple[float, float]] = [intervals[name] for name in _EXPORTS]
    fan_out_seconds: float = max(end for _, end in exports) - min(start for start, _ in exports)
    attributed_logs: list[tuple[str, str]] = re.findall(
        r"asset\s+(\S+)\s+log\s+exporting (\S+)", output
    )

    assert _most_at_once(intervals) == test_case.expected_most_at_once, intervals
    assert fan_out_seconds <= test_case.expected_fan_out_at_most_seconds, intervals
    assert intervals["notify_export_1"][0] >= intervals["export_1"][1], intervals
    assert sorted(attributed_logs) == [(name, name) for name in _EXPORTS], output
    assert _recalled_exporters(project_dir) == [
        (f"asset:{name}", f"asset:{name}") for name in _EXPORTS
    ]
    return intervals


@pytest.mark.parametrize("test_case", _FAN_OUT_CASES, ids=lambda case: case.description)
def test_given_python_assets_reading_a_python_root_when_building_then_they_run_beside_each_other_up_to_concurrency(
    tmp_path: Path, test_case: PythonFanOutBuildTestCase
) -> None:
    intervals: dict[str, tuple[float, float]] = _assert_fan_out(
        tmp_path=tmp_path, test_case=test_case, reads_model=False
    )

    assert all(intervals[name][0] >= intervals["orders"][1] for name in _EXPORTS), intervals


@pytest.mark.parametrize("test_case", _FAN_OUT_CASES, ids=lambda case: case.description)
def test_given_python_assets_reading_a_model_when_building_then_they_run_beside_each_other_up_to_concurrency(
    tmp_path: Path, test_case: PythonFanOutBuildTestCase
) -> None:
    _ = _assert_fan_out(tmp_path=tmp_path, test_case=test_case, reads_model=True)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
