"""Rust comments, character literals and string tokens."""

import re

RUST_TOKEN_PATTERN: re.Pattern[str] = re.compile(
    r"//[^\n]*"
    r"|/\*.*?\*/"
    r'|(?<![A-Za-z0-9_])[bc]?r(?P<hashes>#*)"(?P<raw>.*?)"(?P=hashes)'
    r'|(?<![A-Za-z0-9_])[bc]?"(?P<text>(?:\\.|[^"\\])*)"'
    r"|(?<![A-Za-z0-9_])b?'(?:\\u\{[0-9a-fA-F]{1,6}\}|\\.|[^\\'\n])'",
    re.DOTALL,
)
