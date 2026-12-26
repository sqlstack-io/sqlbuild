from pathlib import Path

import pytest

from scripts.fensu_scopes._helpers.scan import get_fensu_scope_errors
from tests.unit.scripts.fensu_scopes._helpers._test_types import FensuScopeTestCase

_FILES: tuple[str, ...] = (
    "crates/analysis/src/planner_selection/main/split.rs",
    "crates/python/src/records.rs",
    "src/sqlbuild/orders/main/load.py",
)


@pytest.mark.parametrize(
    "test_case",
    [
        FensuScopeTestCase(
            description="entries naming files, directories, name prefixes and globs pass",
            config=(
                '[[dupes.allowlist]]\npaths = ["crates/python/src/records.rs", "src/sqlbuild/"]\n'
                'reason = "src/sqlbuild/gone.py is prose, not an entry."\n\n'
                '[targets.rust.rule_options.XSB072]\npending_budgets = ["crates/python/src/records.rs=3"]\n\n'
                '[[dupes.contract_exemptions]]\ncontract = "src/sqlbuild/orders/main/load.py:Loader"\n\n'
                '[[targets.python.overrides]]\npaths = ["src/sqlbuild/*/main/*.py"]\n'
            ),
            constants='PLANNER: str = "crates/analysis/src/planner_"\nOWNERS = frozenset()\n',
            expected_errors=(),
        ),
        FensuScopeTestCase(
            description="a deleted file in an allow list, budget, glob or constant fails where it is set",
            config=(
                '[[dupes.allowlist]]\npaths = ["crates/python/src/records.rs", "crates/python/src/gone.rs"]\n\n'
                '[targets.rust.rule_options.XSB072]\npending_budgets = ["crates/python/src/values.rs=3"]\n\n'
                '[[targets.python.overrides]]\npaths = ["src/sqlbuild/*/helpers/*.py"]\n'
            ),
            constants=(
                'PLANNER: str = "src/sqlbuild/compiler/planner/"\n'
                'OWNERS = frozenset({"src/sqlbuild/orders/main/load.py", "src/sqlbuild/orders/old.py"})\n'
            ),
            expected_errors=(
                "fensu.toml.dupes.allowlist[0].paths[1]: crates/python/src/gone.rs",
                "fensu.toml.targets.rust.rule_options.XSB072.pending_budgets[0]: "
                "crates/python/src/values.rs=3",
                "fensu.toml.targets.python.overrides[0].paths[0]: src/sqlbuild/*/helpers/*.py",
                "scripts/fensu_policy/constants.py PLANNER: src/sqlbuild/compiler/planner/",
                "scripts/fensu_policy/constants.py OWNERS: src/sqlbuild/orders/old.py",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_fensu_entries_when_checking_scopes_then_only_unmatched_entries_fail(
    tmp_path: Path, test_case: FensuScopeTestCase
) -> None:
    name: str
    for name in _FILES:
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text("")
    (tmp_path / "fensu.toml").write_text(test_case.config)
    (tmp_path / "scripts/fensu_policy").mkdir(parents=True)
    (tmp_path / "scripts/fensu_policy/constants.py").write_text(test_case.constants)

    assert get_fensu_scope_errors(tmp_path) == test_case.expected_errors
