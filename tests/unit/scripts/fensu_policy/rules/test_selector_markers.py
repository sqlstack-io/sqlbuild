from textwrap import dedent

import pytest

from scripts.fensu_policy._helpers.canonical_operations import (
    is_checked_planner_source,
    selector_marker_lines,
)
from tests.unit.scripts.fensu_policy.rules._test_types import PlannerMarkerTestCase

_PLANNER_FILE: str = "crates/sqlbuild-analysis/src/planner_scope/_helpers/selected.rs"


@pytest.mark.parametrize(
    "test_case",
    [
        PlannerMarkerTestCase(
            description="each planner call that strips or splits a marker faults",
            path=_PLANNER_FILE,
            source=dedent(
                """\
                fn name(raw: &str) -> &str {
                    let bare = raw.strip_prefix('+').unwrap_or(raw);
                    let parts: Vec<&str> = bare.split("+").collect();
                    raw.trim_matches(EXPANSION_MARKER)
                }
                """
            ),
            expected_checked=True,
            expected_lines=(2, 3, 4),
        ),
        PlannerMarkerTestCase(
            description="sign parsing, other literals, comments and tests do not fault",
            path=_PLANNER_FILE,
            source=dedent(
                """\
                fn sign(raw: &str) -> bool {
                    // raw.strip_prefix('+') is split_selector_expansion's job
                    matches!(raw.chars().next(), Some('+')) || raw.contains("a+b")
                }
                #[cfg(test)]
                mod tests { fn t() { "+x".strip_prefix('+'); } }
                """
            ),
            expected_checked=True,
            expected_lines=(),
        ),
        PlannerMarkerTestCase(
            description="the marker's owner is not checked",
            path="crates/sqlbuild-analysis/src/planner_selection/main/split_selector_expansion.rs",
            source="fn s(raw: &str) -> &str { raw.trim_start_matches(EXPANSION_MARKER) }\n",
            expected_checked=False,
            expected_lines=(1,),
        ),
        PlannerMarkerTestCase(
            description="planner test files are not checked",
            path="crates/sqlbuild-analysis/src/planner_selection/tests/test_planner_selection.rs",
            source="fn t(raw: &str) -> bool { raw.starts_with('+') }\n",
            expected_checked=False,
            expected_lines=(1,),
        ),
        PlannerMarkerTestCase(
            description="Rust outside the planner is not checked",
            path="crates/sqlbuild-analysis/src/graph/_helpers/jobs.rs",
            source="fn j(raw: &str) -> &str { raw.trim_matches(EXPANSION_MARKER) }\n",
            expected_checked=False,
            expected_lines=(1,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_planner_source_when_finding_marker_parsing_then_only_checked_lines_fault(
    test_case: PlannerMarkerTestCase,
) -> None:
    assert is_checked_planner_source(path=test_case.path) == test_case.expected_checked
    assert tuple(selector_marker_lines(source=test_case.source)) == test_case.expected_lines
