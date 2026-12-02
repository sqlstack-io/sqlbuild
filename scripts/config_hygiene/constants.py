"""Tracked configuration whose text CI prints, and the identifiers it must not carry."""

import re

CHECKED_FILES: tuple[str, ...] = ("fensu.toml",)
TRACKER_ID_PATTERN: re.Pattern[str] = re.compile(
    r"\b(?!(?:UTF|ISO|SHA|RFC|CVE)-)[A-Z][A-Z0-9]*-[0-9]+\b"
)
