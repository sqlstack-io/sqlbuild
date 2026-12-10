from dataclasses import dataclass


@dataclass(frozen=True)
class InvocationTagsTestCase:
    description: str
    args: object
    target: str | None
    external_context: dict[str, object]
    expected_tags: dict[str, str | int]


@dataclass(frozen=True)
class UserQueryTagScopeTestCase:
    description: str
    text: str | None
    expected_tags: dict[str, str | int]


@dataclass(frozen=True)
class NestedInvocationTagsTestCase:
    description: str
    outer_external_context: dict[str, object]
    inner_command: str
    inner_target: str
    expected_tags: dict[str, str | int]
