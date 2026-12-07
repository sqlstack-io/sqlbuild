import subprocess
from pathlib import Path

import pytest

from tests.unit.scripts.prebuilt_wheels._test_types import PrebuiltWheelsTestCase
from tests.unit.scripts.prebuilt_wheels.helpers import check_release, rebuild_paths


@pytest.mark.parametrize(
    "test_case",
    [
        PrebuiltWheelsTestCase(
            description="the release commit has the built commit's tree",
            changes=(),
            deletions=(),
            moves=(),
            expected_return_code=0,
            expected_rebuild_paths=(),
        ),
        PrebuiltWheelsTestCase(
            description="only Rust integration tests, Python tests and benchmarks differ",
            changes=(
                ("crates/sqlbuild-core/tests/test_core.rs", "#[test]\nfn core_again() {}\n"),
                ("crates/sqlbuild-core/tests/helpers.rs", "pub fn helper() {}\n"),
                ("benchmarks/duckshop/run.py", "print('run twice')\n"),
            ),
            deletions=("tests/unit/test_cli.py",),
            moves=(),
            expected_return_code=0,
            expected_rebuild_paths=(),
        ),
        PrebuiltWheelsTestCase(
            description="only the website's pages and docs and the pull request checks differ",
            changes=(
                ("website/public/index.html", "<h1>SQLBuild, faster</h1>\n"),
                ("website/src/content/docs/docs/roadmap.mdx", "# Roadmap, next\n"),
                (".github/workflows/verify.yml", "name: Verify again\n"),
            ),
            deletions=(),
            moves=(),
            expected_return_code=0,
            expected_rebuild_paths=(),
        ),
        PrebuiltWheelsTestCase(
            description="the favicon the UI imports from the website differs",
            changes=(("website/public/favicon.png", "new png\n"),),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=("website/public/favicon.png",),
        ),
        PrebuiltWheelsTestCase(
            description="the publish and dependency cache workflows differ",
            changes=(
                (".github/workflows/publish.yml", "name: Publish now\n"),
                (".github/workflows/dist-dependency-cache.yml", "name: Cache\n"),
            ),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=(
                ".github/workflows/dist-dependency-cache.yml",
                ".github/workflows/publish.yml",
            ),
        ),
        PrebuiltWheelsTestCase(
            description="the wheel smoke-test helper the build job runs differs",
            changes=(("tests/integration/wheel/helpers.py", "def smoke(): return 1\n"),),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=("tests/integration/wheel/helpers.py",),
        ),
        PrebuiltWheelsTestCase(
            description="a Python source file differs",
            changes=(("src/sqlbuild/__init__.py", "VERSION = '2'\n"),),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=("src/sqlbuild/__init__.py",),
        ),
        PrebuiltWheelsTestCase(
            description="a playground template under a tests folder the wheel ships differs",
            changes=(
                ("src/sqlbuild/playground_templates/shop/tests/unit/test_orders.sql", "SELECT 2\n"),
            ),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=(
                "src/sqlbuild/playground_templates/shop/tests/unit/test_orders.sql",
            ),
        ),
        PrebuiltWheelsTestCase(
            description="the workflow that builds the wheels differs",
            changes=((".github/workflows/build-distributions.yml", "name: Build Wheels\n"),),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=(".github/workflows/build-distributions.yml",),
        ),
        PrebuiltWheelsTestCase(
            description="a UI browser test differs, which Tailwind scans for class names",
            changes=(("ui/e2e/layout.spec.ts", "test('layout', () => 'bg-red-500');\n"),),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=("ui/e2e/layout.spec.ts",),
        ),
        PrebuiltWheelsTestCase(
            description="tests and a crate's source differ together",
            changes=(
                ("crates/sqlbuild-core/tests/test_core.rs", "#[test]\nfn core_again() {}\n"),
                ("crates/sqlbuild-core/src/lib.rs", "pub fn core() -> u8 { 1 }\n"),
            ),
            deletions=(),
            moves=(),
            expected_return_code=1,
            expected_rebuild_paths=("crates/sqlbuild-core/src/lib.rs",),
        ),
        PrebuiltWheelsTestCase(
            description="a crate's source file moves into its tests",
            changes=(),
            deletions=(),
            moves=(("crates/sqlbuild-core/src/lib.rs", "crates/sqlbuild-core/tests/lib.rs"),),
            expected_return_code=1,
            expected_rebuild_paths=("crates/sqlbuild-core/src/lib.rs",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_release_commit_when_checking_prebuilt_wheels_then_only_paths_outside_wheels_allow_reuse(
    tmp_path: Path, test_case: PrebuiltWheelsTestCase
) -> None:
    # Given / When
    result: subprocess.CompletedProcess[str] = check_release(tmp_path, test_case)

    # Then
    assert result.returncode == test_case.expected_return_code, result.stdout + result.stderr
    assert rebuild_paths(result.stdout) == list(test_case.expected_rebuild_paths)
