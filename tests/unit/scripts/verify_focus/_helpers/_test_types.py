from dataclasses import dataclass


@dataclass(frozen=True)
class FocusTestCase:
    description: str
    changed: tuple[str, ...]
    expected_shards: tuple[str, ...]


@dataclass(frozen=True)
class ShardPathsTestCase:
    description: str
    makefile: str
    expected_paths: dict[str, tuple[str, ...]]


@dataclass(frozen=True)
class MissingShardTestCase:
    description: str
    makefile: str
    expected_message: str


@dataclass(frozen=True)
class SelectTestCase:
    description: str
    changed_paths: str
    extra_arguments: tuple[str, ...]
    expected_targets: list[str]
