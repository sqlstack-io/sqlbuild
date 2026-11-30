from enum import StrEnum


class ScenarioLocalRunStatus(StrEnum):
    """User-facing outcome for one local scenario replay."""

    PASS = "PASS"
    FAIL = "FAIL"
    ERROR = "ERROR"
    SKIP = "SKIP"
