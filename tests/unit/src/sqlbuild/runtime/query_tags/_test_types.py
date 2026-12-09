from dataclasses import dataclass


@dataclass(frozen=True)
class InvocationTagsTestCase:
    description: str
    args: object
    target: str | None
    external_context: dict[str, object]
    expected_tags: dict[str, str | int]
