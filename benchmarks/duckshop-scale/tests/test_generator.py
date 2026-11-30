"""Checks of the DuckShop Scale generator: shape, determinism, the recorded checksum, and that the
generated project compiles cleanly and its unit tests pass with the checkout's build."""

from __future__ import annotations

import re
import shutil
import subprocess
import sys
from functools import cache
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "duckshop-10k"))

from duckshop10k.manifest import write_project  # noqa: E402
from duckshop_scale.manifest import checksum_line  # noqa: E402
from duckshop_scale.project import build  # noqa: E402


@cache
def files() -> dict[str, str]:
    return build()


def _models() -> dict[str, str]:
    return {p: t for p, t in files().items() if p.startswith("sql/models/") and p.endswith(".sql")}


def test_given_two_builds_when_fingerprinting_then_checksums_match() -> None:
    assert checksum_line(build()) == checksum_line(files())


def test_given_the_generator_when_building_then_matches_recorded_checksum() -> None:
    assert checksum_line(files()) == (HERE / "checksum.txt").read_text()


def test_given_the_project_when_counting_then_it_is_sized_like_a_large_production_project() -> None:
    models = _models()
    loaders = re.findall(
        r'^    \("raw_', files()["python/nodes/loaders/partner_feeds/loaders.py"], re.M
    )
    audits = sum(
        len(re.findall(r"\bnot_null\b|\bunique\b|\baccepted_values\b", t)) for t in models.values()
    )
    incremental = [t for t in models.values() if "materialized incremental" in t]
    # About 3,900 nodes in all: models, loaders, audits and seeds; a group run builds about 3,600.
    assert 3_300 <= len(models) <= 3_450
    assert len(loaders) == 184
    assert audits >= 300
    assert len(incremental) >= 10
    assert 3_500 <= len(models) + len(loaders) + 2 <= 3_650
    assert 3_800 <= len(models) + len(loaders) + audits + 2 <= 3_950


def test_given_the_nightly_group_when_reading_it_then_it_runs_every_job() -> None:
    jobs = sorted(
        p.removeprefix("orchestration/jobs/").removesuffix(".toml")
        for p in files()
        if p.startswith("orchestration/jobs/")
    )
    group = files()["orchestration/job_groups/nightly_job_group.toml"]
    members = re.findall(r'^  "([a-z_]+)",$', group, re.M)
    assert 60 <= len(jobs) <= 66
    assert sorted(members) == jobs


def test_given_the_nightly_group_when_reading_its_jobs_then_each_model_is_in_exactly_one() -> None:
    folders = [
        word
        for path, text in files().items()
        if path.startswith("orchestration/jobs/")
        for word in re.findall(r'^select = "([^"]*)"$', text, re.M)[0].split()
        if word.startswith("sql/models/")
    ]
    owners = {path: [f for f in folders if path.startswith(f"{f}/")] for path in _models()}
    assert [path for path, found in owners.items() if len(found) != 1] == []


def test_given_the_project_when_reading_it_then_the_failures_on_purpose_are_there() -> None:
    project = files()
    assert "raise ConnectionError(" in project["python/nodes/loaders/partner_feeds/loaders.py"]
    assert any("THEN 'n/a' ELSE '1' END AS INTEGER" in t for t in _models().values())
    assert any("CAST('2026-02-30' AS DATE)" in t for t in _models().values())
    returns = project["sql/sources/stores.yml"]
    assert re.search(r"CAST\(i % \d+ AS VARCHAR\)", returns)


@pytest.fixture(scope="module")
def written(tmp_path_factory: pytest.TempPathFactory) -> Path:
    out = tmp_path_factory.mktemp("duckshop-scale") / "project"
    write_project(files(), out)
    return out


def _sqb() -> str:
    found = shutil.which("sqb", path=str(Path(sys.executable).parent)) or shutil.which("sqb")
    assert found, "sqb is not installed in this environment"
    return found


def test_given_the_written_project_when_compiling_then_it_has_no_errors_or_warnings(
    written: Path,
) -> None:
    result = subprocess.run([_sqb(), "compile"], cwd=written, capture_output=True, text=True)
    assert result.returncode == 0, result.stdout[-3000:] + result.stderr[-3000:]
    assert re.search(
        r"Project compiled\s+3\d{3} models, 2 seeds, 0 functions, 0 errors, 0 warnings",
        result.stdout + result.stderr,
    )


def test_given_the_written_project_when_testing_then_every_unit_test_passes(written: Path) -> None:
    result = subprocess.run([_sqb(), "test"], cwd=written, capture_output=True, text=True)
    assert result.returncode == 0, result.stdout[-3000:] + result.stderr[-3000:]
    assert "FAIL=0" in result.stdout + result.stderr
