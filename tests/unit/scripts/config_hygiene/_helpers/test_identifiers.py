from pathlib import Path

import pytest

from scripts.config_hygiene._helpers.identifiers import get_config_hygiene_errors, tracker_id_lines
from tests.unit.scripts.config_hygiene._helpers._test_types import TrackerIdLinesTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        TrackerIdLinesTestCase(
            description="a tracker identifier in a reason",
            text='[x]\nreason = "for_each (ABC-123) is the eleventh"\n',
            expected_lines=(2,),
        ),
        TrackerIdLinesTestCase(
            description="identifiers joined by a slash on later lines",
            text='a = 1\nb = 2\nreason = "the XY-12/XY-13 merge"\nc = "Q2-7"\n',
            expected_lines=(3, 4),
        ),
        TrackerIdLinesTestCase(
            description="encodings, standards, rule codes and pull requests are not identifiers",
            text=(
                'reason = "UTF-16 units, ISO-8601 dates, SHA-256, RFC-3339, CVE-2024-1"\n'
                'rule = "FFT103"\nreason = "#1560 grew it to 51,122; one-to-one, x-1"\n'
            ),
            expected_lines=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_config_text_when_scanning_then_reports_lines_citing_tracker_ids(
    test_case: TrackerIdLinesTestCase,
) -> None:
    assert tracker_id_lines(test_case.text) == test_case.expected_lines


@pytest.mark.parametrize(
    "test_case",
    [
        TrackerIdLinesTestCase(
            description="the error names the line but not the identifier",
            text='a = 1\nreason = "ABC-123"\n',
            expected_lines=(2,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_tracker_id_in_fensu_toml_when_checking_then_error_omits_the_id(
    test_case: TrackerIdLinesTestCase, tmp_path: Path
) -> None:
    _ = (tmp_path / "fensu.toml").write_text(test_case.text, encoding="utf-8")

    errors: tuple[str, ...] = get_config_hygiene_errors(tmp_path)

    assert [error.split(" ", 1)[0] for error in errors] == [
        f"fensu.toml:{line}" for line in test_case.expected_lines
    ]
    assert not any("ABC" in error for error in errors)
