"""What marks a Release Please commit and which commits its changelog must list."""

import re

MANIFEST_FILE: str = ".release-please-manifest.json"
CHANGELOG_FILE: str = "CHANGELOG.md"
CONFIG_FILE: str = "release-please-config.json"
CONVENTIONAL_SUBJECT: re.Pattern[str] = re.compile(
    r"^(?P<type>\w+)(?:\([^)]*\))?(?P<breaking>!)?: "
)
BREAKING_FOOTERS: tuple[str, ...] = ("BREAKING CHANGE:", "BREAKING-CHANGE:")
