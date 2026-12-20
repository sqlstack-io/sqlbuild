from pathlib import Path

from tests.unit.scripts.python_boundary.main._test_types import PythonBoundaryTestCase


def write_boundary_project(root: Path, test_case: PythonBoundaryTestCase) -> None:
    """Write source trees under src/sqlbuild and src/dagnet and their python-boundary.toml."""
    trees: dict[str, dict[str, str]] = {
        "sqlbuild": test_case.source_files,
        "dagnet": test_case.dagnet_files,
    }
    package: str
    files: dict[str, str]
    for package, files in trees.items():
        for relative_path, contents in files.items():
            path: Path = root / "src" / package / relative_path
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(contents, encoding="utf-8")
    (root / "python-boundary.toml").write_text(test_case.policy, encoding="utf-8")
