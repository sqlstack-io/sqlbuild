from dataclasses import dataclass, field


@dataclass(frozen=True)
class PythonBoundaryTestCase:
    description: str
    source_files: dict[str, str]
    policy: str
    expected_messages: tuple[str, ...]
    dagnet_files: dict[str, str] = field(default_factory=dict)
