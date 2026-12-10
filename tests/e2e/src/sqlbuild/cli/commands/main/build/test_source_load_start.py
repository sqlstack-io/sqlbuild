"""A managed source loads once its own upstream ends, not once every Python node in the run ends."""

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import SourceLoadStartTestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_SLOW_SECONDS: float = 2.0
_TIMELINE: str = (
    "import threading\nimport time\nfrom pathlib import Path\n\n"
    "_lock = threading.Lock()\n\n\n"
    "def mark(name: str, event: str) -> None:\n"
    "    with _lock, (Path(__file__).parents[2] / 'timeline.txt').open('a') as timeline:\n"
    "        timeline.write(f'{name} {event} {time.monotonic()}\\n')\n"
)


def _export(index: int, *, seconds: float, reads_model: bool) -> str:
    return (
        "import time\n"
        "from python.nodes.timeline import mark\n"
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.refs import model\n\n\n"
        + ('@asset(depends_on=model("base_orders"))\n' if reads_model else "@asset()\n")
        + f"def export_{index}(ctx):\n"
        f'    """Upload order file {index}."""\n'
        f'    mark("export_{index}", "start")\n'
        f"    time.sleep({seconds})\n"
        f'    mark("export_{index}", "end")\n'
    )


def _loader(index: int) -> str:
    return (
        f"from python.nodes.exports.export_{index}.asset import export_{index}\n"
        "from python.nodes.timeline import mark\n"
        "from sqlbuild.loaders import loader\n\n\n"
        f'@loader(write_strategy="replace", depends_on=[export_{index}])\n'
        f"def orders_{index}(ctx):\n"
        f'    """Orders from file {index}."""\n'
        f'    mark("orders_{index}", "start")\n'
        f'    return [{{"order_id": {index}}}]\n'
    )


def _files(*, reads_model: bool) -> dict[str, str]:
    return {
        "sqlbuild_project.toml": (
            'name = "shop"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n\n'
            '[targets.dev]\nschema = "main"\n\n'
            f"[settings]\nallow_warehouse_round_trips = {str(reads_model).lower()}\n"
        ),
        "python/nodes/timeline.py": _TIMELINE,
        "python/nodes/exports/export_1/asset.py": _export(1, seconds=0, reads_model=reads_model),
        "python/nodes/exports/export_2/asset.py": _export(
            2, seconds=_SLOW_SECONDS, reads_model=reads_model
        ),
        "python/nodes/loaders/orders_1/loader.py": _loader(1),
        "python/nodes/loaders/orders_2/loader.py": _loader(2),
        "sql/sources/orders.yml": (
            "sources:\n"
            "  - name: orders_1\n    description: Orders from file 1.\n    managed: true\n"
            "  - name: orders_2\n    description: Orders from file 2.\n    managed: true\n"
        ),
        "sql/models/base_orders.sql": (
            "MODEL (description 'Orders the exports read.', materialized table);\n"
            "SELECT 1 AS order_id\n"
        ),
        "sql/models/all_orders.sql": (
            "MODEL (description 'Orders from every file.', materialized table);\n"
            'SELECT order_id FROM __source("orders_1")\n'
            'UNION ALL SELECT order_id FROM __source("orders_2")\n'
        ),
    }


def _marks(timeline: str) -> dict[tuple[str, str], float]:
    """When each node's function marked each event."""

    marks: dict[tuple[str, str], float] = {}
    for line in timeline.splitlines():
        name, event, at = line.split()
        marks[(name, event)] = float(at)
    return marks


@pytest.mark.parametrize(
    "test_case",
    [
        SourceLoadStartTestCase(
            description="exports reading no model",
            exports_read_a_model=False,
        ),
        SourceLoadStartTestCase(
            description="exports reading a model",
            exports_read_a_model=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_source_fed_by_a_fast_export_when_another_export_is_slow_then_it_loads_before_that_export_ends(
    tmp_path: Path, test_case: SourceLoadStartTestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files=_files(reads_model=test_case.exports_read_a_model),
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--concurrency", "4"), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr
    marks: dict[tuple[str, str], float] = _marks((project_dir / "timeline.txt").read_text())

    assert result.returncode == 0, output
    assert marks[("orders_1", "start")] >= marks[("export_1", "end")], marks
    assert marks[("orders_1", "start")] < marks[("export_2", "end")], marks
    assert marks[("orders_2", "start")] >= marks[("export_2", "end")], marks


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
