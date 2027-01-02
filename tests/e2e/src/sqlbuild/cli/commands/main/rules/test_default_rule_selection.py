"""E2E coverage of Rule selection: no configurable Rule runs until `[rules] select` names it."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.rules._test_types import (
    DefaultRuleSelectionCase,
    InlineQueryBoundaryCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.rules.helpers import write_rule_selection_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, run_sqb

_MODELS: dict[str, str] = {
    "orders": "SELECT 1 AS order_id, 10 AS amount\n",
    "lines": "SELECT 1 AS order_id, 2 AS line_id\n",
    "null_comparison": 'SELECT order_id FROM __ref("orders") WHERE amount = NULL\n',
    "comma_join": 'SELECT o.order_id FROM __ref("orders") AS o, __ref("lines") AS l\n',
    "join_on_true": 'SELECT o.order_id FROM __ref("orders") AS o JOIN __ref("lines") AS l ON TRUE\n',
    "unordered_limit": 'SELECT order_id FROM __ref("orders") LIMIT 5\n',
    "ranked_lines": (
        "SELECT order_id, row_number() OVER (PARTITION BY order_id ORDER BY amount) AS n"
        ' FROM __ref("orders")\n'
    ),
    "derived_table": 'SELECT a.order_id FROM (SELECT order_id FROM __ref("orders")) AS a\n',
    "natural_join": 'SELECT order_id FROM __ref("orders") NATURAL JOIN __ref("lines")\n',
}
_SEVEN_CODES: frozenset[str] = frozenset(
    {
        "SQLCLEAN001",
        "SQLCLEAN002",
        "SQLCLEAN003",
        "SQLCLEAN004",
        "SQLCLEAN018",
        "SQLCLEAN039",
        "SQLCLEAN051",
    }
)
_FORMER_DEFAULTS: list[str] = [
    f"SQLCLEAN{number}"
    for number in (
        "001",
        "002",
        "003",
        "004",
        "005",
        "006",
        "007",
        "009",
        "010",
        "018",
        "019",
        "020",
        "039",
        "046",
        "047",
        "048",
        "051",
        "052",
        "053",
    )
]
_RULE_CODE: re.Pattern[str] = re.compile(r"\bX?SQ(?:LCLEAN|BR)[A-Z]*\d{3}\b")
_OLD_NOTICE: str = "Using default rules"
_BOUNDARY_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/inline_query_relations"


@pytest.mark.parametrize(
    "test_case",
    [
        DefaultRuleSelectionCase(
            description="without select no configurable Rule runs",
            rules_section="",
            command=("compile", "--no-cache"),
            expected_exit=0,
            expected_codes=frozenset(),
        ),
        DefaultRuleSelectionCase(
            description="without select build runs no configurable Rule",
            rules_section="",
            command=("build",),
            expected_exit=0,
            expected_codes=frozenset(),
        ),
        DefaultRuleSelectionCase(
            description="without select JSON compile reports no Rule finding",
            rules_section="",
            command=("compile", "--no-cache", "--json"),
            expected_exit=0,
            expected_codes=frozenset(),
        ),
        DefaultRuleSelectionCase(
            description="empty select runs no configurable Rule",
            rules_section="\n[rules]\nselect = []\n",
            command=("compile", "--no-cache"),
            expected_exit=0,
            expected_codes=frozenset(),
        ),
        DefaultRuleSelectionCase(
            description="the former default SQL Rules bring back exactly the seven findings",
            rules_section=f"\n[rules]\nselect = {json.dumps(_FORMER_DEFAULTS)}\n",
            command=("compile", "--no-cache"),
            expected_exit=1,
            expected_codes=_SEVEN_CODES,
        ),
        DefaultRuleSelectionCase(
            description="an exact code runs only that Rule",
            rules_section='\n[rules]\nselect = ["SQLCLEAN004"]\n',
            command=("compile", "--no-cache"),
            expected_exit=1,
            expected_codes=frozenset({"SQLCLEAN004"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_rule_selection_when_compiling_init_project_then_only_selected_rules_run(
    test_case: DefaultRuleSelectionCase, tmp_path: Path
) -> None:
    project_dir: Path = write_rule_selection_project(
        tmp_path=tmp_path, rules_section=test_case.rules_section, models=_MODELS
    )

    ran: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    output: str = ran.stdout + ran.stderr
    assert (ran.returncode, set(_RULE_CODE.findall(output)), _OLD_NOTICE in output) == (
        test_case.expected_exit,
        set(test_case.expected_codes),
        False,
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        DefaultRuleSelectionCase(
            description="the SQL family reports the seven among every SQL Rule",
            rules_section='\n[rules]\nselect = ["SQLCLEAN"]\n',
            command=("compile", "--no-cache"),
            expected_exit=1,
            expected_codes=_SEVEN_CODES,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_family_selector_when_compiling_init_project_then_its_rules_include_the_seven(
    test_case: DefaultRuleSelectionCase, tmp_path: Path
) -> None:
    project_dir: Path = write_rule_selection_project(
        tmp_path=tmp_path, rules_section=test_case.rules_section, models=_MODELS
    )

    ran: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    output: str = ran.stdout + ran.stderr
    assert (ran.returncode, set(_RULE_CODE.findall(output)) & test_case.expected_codes) == (
        test_case.expected_exit,
        set(test_case.expected_codes),
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        InlineQueryBoundaryCase(
            description="SQLCLEAN039 reports FROM and JOIN derived tables, not expression or LATERAL queries",
            fixture=_BOUNDARY_FIXTURE,
            expected_findings_file=_BOUNDARY_FIXTURE / "expected_findings.json",
            expected_exit=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_inline_queries_when_selecting_sqlclean039_then_only_from_and_join_relations_are_reported(
    test_case: InlineQueryBoundaryCase, tmp_path: Path
) -> None:
    shutil.copytree(test_case.fixture, tmp_path, dirs_exist_ok=True)
    expected: list[list[object]] = json.loads(
        test_case.expected_findings_file.read_text(encoding="utf-8")
    )["findings"]

    ran: subprocess.CompletedProcess[str] = run_sqb(
        command=("compile", "--json", "--no-cache"), project_dir=tmp_path
    )

    diagnostics: list[dict[str, object]] = json.loads(ran.stdout)["diagnostics"]
    reported: list[list[object]] = sorted(
        [item["code"], item["path"], item["line"], item["column"]] for item in diagnostics
    )
    assert (ran.returncode, reported) == (test_case.expected_exit, sorted(expected)), (
        ran.stdout + ran.stderr
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
