import pytest

from scripts.sqlbabel_pin._helpers.pins import (
    crate_revs,
    locked_sources,
    pin_errors,
    python_version,
)
from tests.unit.scripts.sqlbabel_pin._helpers._test_types import SqlBabelPinTestCase

_GIT: str = "https://github.com/sqlstack-io/sqlbabel.git"
_TAGGED: str = "a" * 40
_OTHER: str = "b" * 40
_RETIRED: str = "https://github.com/sqlstack-io/sqlquack.git"


@pytest.mark.parametrize(
    "test_case",
    [
        SqlBabelPinTestCase(
            description="every crate at the tag of the pinned package",
            dependencies=("sqlbabel-cli==0.40.0", "sqlbabel==0.39.0"),
            workspace_dependencies={
                "sqlbabel-parse": {"git": _GIT, "rev": _TAGGED},
                "sqlbabel-syntax": {"git": _GIT, "rev": _TAGGED, "features": ["duckdb"]},
                "sqlclean": {"git": "https://github.com/sqlstack-io/sqlclean.git", "rev": _OTHER},
                "stacker": "0.1",
            },
            tags={"0.39.0": _TAGGED, "0.40.0": _OTHER},
            lock_sources=(
                ("sqlbabel-parse", f"git+{_GIT}?rev={_TAGGED}#{_TAGGED}"),
                (
                    "sqlclean",
                    f"git+https://github.com/sqlstack-io/sqlclean.git?rev={_OTHER}#{_OTHER}",
                ),
                ("stacker", "registry+https://github.com/rust-lang/crates.io-index"),
            ),
            expected_errors=(),
        ),
        SqlBabelPinTestCase(
            description="one crate left on another commit",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={
                "sqlbabel-syntax": {"git": _GIT, "rev": _TAGGED},
                "sqlbabel-parse": {"git": _GIT, "rev": _OTHER},
            },
            tags={"0.39.0": _TAGGED},
            lock_sources=(),
            expected_errors=(
                f"Cargo.toml pins sqlbabel-parse to rev {_OTHER}, not {_TAGGED}, the commit of "
                "v0.39.0 that pyproject.toml pins",
            ),
        ),
        SqlBabelPinTestCase(
            description="a crate on a branch has no rev",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"sqlbabel-parse": {"git": _GIT, "branch": "main"}},
            tags={"0.39.0": _TAGGED},
            lock_sources=(),
            expected_errors=(
                f"Cargo.toml pins sqlbabel-parse to rev None, not {_TAGGED}, the commit of "
                "v0.39.0 that pyproject.toml pins",
            ),
        ),
        SqlBabelPinTestCase(
            description="the pinned version has no release tag",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"sqlbabel-parse": {"git": _GIT, "rev": _TAGGED}},
            tags={"0.38.0": _TAGGED},
            lock_sources=(),
            expected_errors=(f"{_GIT} has no tag v0.39.0",),
        ),
        SqlBabelPinTestCase(
            description="the package is a range, not an exact pin",
            dependencies=("sqlbabel>=0.39.0",),
            workspace_dependencies={"sqlbabel-parse": {"git": _GIT, "rev": _TAGGED}},
            tags={"0.39.0": _TAGGED},
            lock_sources=(),
            expected_errors=("pyproject.toml does not pin sqlbabel with ==",),
        ),
        SqlBabelPinTestCase(
            description="no crate depends on SQLBabel",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"stacker": "0.1"},
            tags={"0.39.0": _TAGGED},
            lock_sources=(),
            expected_errors=(f"Cargo.toml has no dependency on {_GIT}",),
        ),
        SqlBabelPinTestCase(
            description="another dependency still builds SQLQuack's parser",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"sqlbabel-parse": {"git": _GIT, "rev": _TAGGED}},
            tags={"0.39.0": _TAGGED},
            lock_sources=(
                ("sqlbabel-parse", f"git+{_GIT}?rev={_TAGGED}#{_TAGGED}"),
                ("sqlquack-parse", f"git+{_RETIRED}?rev={_OTHER}#{_OTHER}"),
            ),
            expected_errors=(
                f"Cargo.lock builds sqlquack-parse 0.1.0 from git+{_RETIRED}?rev={_OTHER}#{_OTHER}, "
                f"not git+{_GIT}?rev={_TAGGED}#{_TAGGED}; move the dependency that needs it to v0.39.0",
            ),
        ),
        SqlBabelPinTestCase(
            description="another dependency builds SQLBabel at another commit",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"sqlbabel-parse": {"git": _GIT, "rev": _TAGGED}},
            tags={"0.39.0": _TAGGED},
            lock_sources=(("sqlbabel-syntax", f"git+{_GIT}?rev={_OTHER}#{_OTHER}"),),
            expected_errors=(
                f"Cargo.lock builds sqlbabel-syntax 0.1.0 from git+{_GIT}?rev={_OTHER}#{_OTHER}, "
                f"not git+{_GIT}?rev={_TAGGED}#{_TAGGED}; move the dependency that needs it to v0.39.0",
            ),
        ),
        SqlBabelPinTestCase(
            description="a second build of the same crate sorts before the tagged one",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"sqlbabel-syntax": {"git": _GIT, "rev": _TAGGED}},
            tags={"0.39.0": _OTHER},
            lock_sources=(
                ("sqlbabel-syntax", f"git+{_GIT}?rev={_TAGGED}#{_TAGGED}"),
                ("sqlbabel-syntax", f"git+{_GIT}?rev={_OTHER}#{_OTHER}"),
            ),
            expected_errors=(
                f"Cargo.toml pins sqlbabel-syntax to rev {_TAGGED}, not {_OTHER}, the commit of "
                "v0.39.0 that pyproject.toml pins",
                f"Cargo.lock builds sqlbabel-syntax 0.1.0 from git+{_GIT}?rev={_TAGGED}#{_TAGGED}, "
                f"not git+{_GIT}?rev={_OTHER}#{_OTHER}; move the dependency that needs it to v0.39.0",
            ),
        ),
        SqlBabelPinTestCase(
            description="the tagged commit reached through a tag or another URL spelling",
            dependencies=("sqlbabel==0.39.0",),
            workspace_dependencies={"sqlbabel-parse": {"git": _GIT, "rev": _TAGGED}},
            tags={"0.39.0": _TAGGED},
            lock_sources=(
                ("sqlbabel-parse", f"git+{_GIT}?rev={_TAGGED}#{_TAGGED}"),
                ("sqlbabel-syntax", f"git+{_GIT}?tag=v0.39.0#{_TAGGED}"),
                (
                    "sqlbabel-tokenize",
                    f"git+https://github.com/sqlstack-io/sqlbabel?rev={_TAGGED}#{_TAGGED}",
                ),
            ),
            expected_errors=(
                f"Cargo.lock builds sqlbabel-syntax 0.1.0 from git+{_GIT}?tag=v0.39.0#{_TAGGED}, "
                f"not git+{_GIT}?rev={_TAGGED}#{_TAGGED}; move the dependency that needs it to v0.39.0",
                "Cargo.lock builds sqlbabel-tokenize 0.1.0 from "
                f"git+https://github.com/sqlstack-io/sqlbabel?rev={_TAGGED}#{_TAGGED}, "
                f"not git+{_GIT}?rev={_TAGGED}#{_TAGGED}; move the dependency that needs it to v0.39.0",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqlbabel_pins_when_checked_then_crates_must_build_from_the_package_release_tag(
    test_case: SqlBabelPinTestCase,
) -> None:
    errors: tuple[str, ...] = pin_errors(
        version=python_version({"project": {"dependencies": list(test_case.dependencies)}}),
        revs=crate_revs({"workspace": {"dependencies": dict(test_case.workspace_dependencies)}}),
        locked=locked_sources(
            {
                "package": [
                    {"name": name, "version": "0.1.0", "source": source}
                    for name, source in test_case.lock_sources
                ]
            }
        ),
        commit_of=test_case.tags.get,
    )

    assert errors == test_case.expected_errors
