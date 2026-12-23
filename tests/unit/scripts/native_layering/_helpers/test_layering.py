from pathlib import Path

import pytest

from scripts.native_layering._helpers.layering import get_native_layering_errors
from tests.unit.scripts.native_layering._helpers._test_types import (
    NativeLayeringTestCase,
    RepositoryLayeringTestCase,
)
from tests.unit.scripts.native_layering._helpers.helpers import write_workspace

ORDER: tuple[str, ...] = (
    "dagnet-graph",
    "sqlbuild-core",
    "sqlbuild-sqltext",
    "sqlbuild-analysis",
    "sqlbuild-python-base",
    "sqlbuild-python",
)
LAYERED: dict[str, tuple[str, ...]] = {
    "dagnet-graph": ("serde",),
    "sqlbuild-core": ("dagnet-graph",),
    "sqlbuild-sqltext": ("sqlbuild-core",),
    "sqlbuild-analysis": ("sqlbuild-core", "sqlbuild-sqltext", "polyglot-sql"),
    "sqlbuild-python-base": ("sqlbuild-analysis", "pyo3"),
    "sqlbuild-python": ("sqlbuild-python-base", "pyo3"),
}
EXTERNAL: dict[str, tuple[str, ...]] = {
    "polyglot-sql": ("serde",),
    "pyo3": ("pyo3-ffi",),
    "pyo3-ffi": (),
    "serde": (),
}


@pytest.mark.parametrize(
    "test_case",
    [
        NativeLayeringTestCase(
            description="one-way layers with PyO3 only in the listed Python crates",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            expected_errors=(),
        ),
        NativeLayeringTestCase(
            description="product crate may use product features and depend on core crates",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            manifest_extras={"sqlbuild-core": "\n[features]\nsqlbuild-extra = []\n"},
            sources={"sqlbuild-core": '#[cfg(feature = "sqlbuild-extra")]\nmod extra;\n'},
            expected_errors=(),
        ),
        NativeLayeringTestCase(
            description="host-free module reaches only itself and core crates",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            host_free_modules={
                "sqlbuild-core/src/run_core": (
                    "use crate::run_core::types::RunHost;\n"
                    "use dagnet_graph::Graph;\n"
                    '/// Its host, such as crate::runs::SqlRunHost, names "sqb_runs".\n'
                    'const TABLE: &str = "{prefix}runs";\n'
                )
            },
            expected_errors=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_layered_workspace_when_checking_then_returns_no_errors(
    tmp_path: Path, test_case: NativeLayeringTestCase
) -> None:
    write_workspace(tmp_path, test_case)

    assert get_native_layering_errors(tmp_path) == test_case.expected_errors


@pytest.mark.parametrize(
    "test_case",
    [
        NativeLayeringTestCase(
            description="lower crate depends on a later layer",
            crate_dependencies={**LAYERED, "sqlbuild-core": ("sqlbuild-sqltext",)},
            external_dependencies=EXTERNAL,
            order=ORDER,
            expected_errors=(
                "sqlbuild-core depends on sqlbuild-sqltext, which is not in an earlier layer.",
            ),
        ),
        NativeLayeringTestCase(
            description="analysis reaches PyO3 through an external crate",
            crate_dependencies={
                **LAYERED,
                "sqlbuild-analysis": ("sqlbuild-core", "polyglot-sql", "python-bridge"),
            },
            external_dependencies={**EXTERNAL, "python-bridge": ("pyo3",)},
            order=ORDER,
            expected_errors=(
                "sqlbuild-analysis depends on pyo3; only sqlbuild-python-base, sqlbuild-python may.",
            ),
        ),
        NativeLayeringTestCase(
            description="crate below the polyglot floor uses polyglot",
            crate_dependencies={**LAYERED, "sqlbuild-sqltext": ("sqlbuild-core", "polyglot-sql")},
            external_dependencies=EXTERNAL,
            order=ORDER,
            expected_errors=(
                "sqlbuild-sqltext depends on polyglot-sql, which starts at sqlbuild-analysis.",
            ),
        ),
        NativeLayeringTestCase(
            description="aliased workspace dependency points upward",
            crate_dependencies={**LAYERED, "sqlbuild-core": ("text",)},
            external_dependencies=EXTERNAL,
            order=ORDER,
            workspace_aliases={"text": "sqlbuild-sqltext"},
            expected_errors=(
                "sqlbuild-core depends on sqlbuild-sqltext, which is not in an earlier layer.",
            ),
        ),
        NativeLayeringTestCase(
            description="workspace crate missing from the layer order",
            crate_dependencies={**LAYERED, "sqlbuild-extra": ("sqlbuild-core",)},
            external_dependencies=EXTERNAL,
            order=ORDER,
            expected_errors=(
                "Workspace crate sqlbuild-extra is missing from the native layer order.",
            ),
        ),
        NativeLayeringTestCase(
            description="core crate depends on an earlier product crate",
            crate_dependencies={
                **LAYERED,
                "dagnet-planner": ("dagnet-graph", "sqlbuild-sqltext"),
            },
            external_dependencies=EXTERNAL,
            order=(*ORDER[:3], "dagnet-planner", *ORDER[3:]),
            expected_errors=(
                "dagnet-planner depends on sqlbuild-core; dagnet-* crates must not depend on "
                "sqlbuild-* crates.",
                "dagnet-planner depends on sqlbuild-sqltext; dagnet-* crates must not depend on "
                "sqlbuild-* crates.",
            ),
        ),
        NativeLayeringTestCase(
            description="core crate reaches a product crate through an external crate",
            crate_dependencies={**LAYERED, "dagnet-graph": ("serde", "graph-glue")},
            external_dependencies={**EXTERNAL, "graph-glue": ("sqlbuild-core",)},
            order=ORDER,
            expected_errors=(
                "dagnet-graph depends on sqlbuild-core; dagnet-* crates must not depend on "
                "sqlbuild-* crates.",
            ),
        ),
        NativeLayeringTestCase(
            description="core crate declares a product feature",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            manifest_extras={"dagnet-graph": "\n[features]\nsqlbuild = []\n"},
            expected_errors=(
                "dagnet-graph declares feature 'sqlbuild'; dagnet-* crates must not use "
                "sqlbuild features.",
            ),
        ),
        NativeLayeringTestCase(
            description="core crate enables a product feature on a target-specific dependency",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            manifest_extras={
                "dagnet-graph": (
                    "\n[target.'cfg(unix)'.dependencies]\n"
                    'serde = { version = "1", features = ["sqlbuild"] }\n'
                )
            },
            expected_errors=(
                "dagnet-graph declares feature 'sqlbuild'; dagnet-* crates must not use "
                "sqlbuild features.",
            ),
        ),
        NativeLayeringTestCase(
            description="core crate inherits a product feature from the workspace dependency",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            workspace_dependency_extras='serde = { version = "1", features = ["sqlbuild"] }\n',
            expected_errors=(
                "dagnet-graph declares feature 'sqlbuild'; dagnet-* crates must not use "
                "sqlbuild features.",
            ),
        ),
        NativeLayeringTestCase(
            description="core crate source tests a product feature",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            sources={"dagnet-graph": 'pub fn host() {}\n#[cfg(feature = "sqlbuild")]\nmod sql;\n'},
            expected_errors=("dagnet-graph tests a sqlbuild feature at src/lib.rs:2.",),
        ),
        NativeLayeringTestCase(
            description="worker names and table prefixes belong to the host, not the core",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            sources={
                "sqlbuild-core": 'const ENV: &str = "SQLBUILD_WORKER_CLAIM";',
                "dagnet-graph": (
                    '// Supplied by the host, for example "SQLBUILD_WORKER_CLAIM".\n'
                    'const ENV: &str = "SQLBUILD_WORKER_CLAIM";\n'
                    'const JOB: &str = r#"Local\\sqlbuild-worker-"#;\n'
                    'const DIR: &str = ".sqlbuild/workers";\n'
                    'const QUERY: &str = "SELECT id FROM _sqb_runs";\n'
                    'const SQL: &str = "SELECT * FROM\\nsqb_runs";\n'
                    'const RAW: &str = r"folder\\nsqb_runs";\n'
                    'const OTHER: &str = "nosqlbuilder";\n'
                ),
            },
            expected_errors=tuple(
                f"dagnet-graph hardcodes a host name at src/lib.rs:{line}; pass it from the host."
                for line in (2, 3, 4, 5, 6)
            ),
        ),
        NativeLayeringTestCase(
            description="host-free module names the rest of its crate, a product crate or the host",
            crate_dependencies=LAYERED,
            external_dependencies=EXTERNAL,
            order=ORDER,
            host_free_modules={
                "sqlbuild-core/src/run_core": (
                    "use crate::run_core::types::RunHost;\n"
                    "use crate::runs::models::RunRequest;\n"
                    "type Host = crate::run_core::Host<crate::runs::SqlRunHost>;\n"
                    "use sqlbuild_recall::schema::Table;\n"
                    'const TABLE: &str = "SELECT run_id FROM sqb_runs";\n'
                    "use crate::{run_core::types::RunHost, runs::models::RunRequest};\n"
                )
            },
            expected_errors=(
                "sqlbuild-core/src/run_core/mod.rs:2 reaches outside host-free module "
                "sqlbuild-core/src/run_core; pass it through the host trait.",
                "sqlbuild-core/src/run_core/mod.rs:3 reaches outside host-free module "
                "sqlbuild-core/src/run_core; pass it through the host trait.",
                "sqlbuild-core/src/run_core/mod.rs:4 reaches outside host-free module "
                "sqlbuild-core/src/run_core; pass it through the host trait.",
                "sqlbuild-core/src/run_core/mod.rs:6 reaches outside host-free module "
                "sqlbuild-core/src/run_core; pass it through the host trait.",
                "sqlbuild-core/src/run_core/mod.rs:5 hardcodes a host name; pass it from the host.",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_layering_violation_when_checking_then_reports_it(
    tmp_path: Path, test_case: NativeLayeringTestCase
) -> None:
    write_workspace(tmp_path, test_case)

    assert get_native_layering_errors(tmp_path) == test_case.expected_errors


@pytest.mark.parametrize(
    "test_case",
    [
        RepositoryLayeringTestCase(
            description="repository crates follow their declared layers",
            expected_errors=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_repository_workspace_when_checking_then_layers_hold(
    test_case: RepositoryLayeringTestCase,
) -> None:
    repository: Path = Path(__file__).resolve().parents[5]

    assert get_native_layering_errors(repository) == test_case.expected_errors


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
