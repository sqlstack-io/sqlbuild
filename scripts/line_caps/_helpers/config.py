"""Read the tracked crate caps from fensu.toml, rewrite them, and read allowance files."""

from __future__ import annotations

import tomllib

from scripts.line_caps.constants import (
    ALLOWANCE_TABLE,
    CAP_KEY,
    CAP_VALUE,
    RUST_OVERRIDES_HEADER,
)
from scripts.line_caps.models import Allowance


def tracked_caps(fensu_text: str) -> dict[str, int]:
    """Each Rust crate code-line cap in fensu.toml, by the Cargo.toml path it overrides."""
    config: dict[str, object] = tomllib.loads(fensu_text)
    targets: object = config.get("targets", {})
    rust: object = targets.get("rust", {}) if isinstance(targets, dict) else {}
    overrides: object = rust.get("threshold_overrides", []) if isinstance(rust, dict) else []
    caps: dict[str, int] = {}
    for override in overrides if isinstance(overrides, list) else []:
        cap: object = override.get("thresholds", {}).get(CAP_KEY)
        if isinstance(cap, int):
            for path in override.get("paths", []):
                caps[path] = cap
    return caps


def with_caps(*, fensu_text: str, caps: dict[str, int]) -> str:
    """fensu.toml with the cap of each named crate set to the given value."""
    sections: list[str] = fensu_text.split(RUST_OVERRIDES_HEADER)
    for index, section in enumerate(sections[1:], start=1):
        paths: tuple[str, ...] = tuple(path for path in caps if f'"{path}"' in section)
        if paths and CAP_VALUE.search(section):
            sections[index] = CAP_VALUE.sub(rf"\g<1>{caps[paths[0]]}", section, count=1)
    return RUST_OVERRIDES_HEADER.join(sections)


def parse_allowances(
    *, files: dict[str, str], caps: dict[str, int]
) -> tuple[tuple[Allowance, ...], tuple[str, ...]]:
    """The allowances in each file, and what is wrong with any of them."""
    allowances: list[Allowance] = []
    errors: list[str] = []
    for file, text in sorted(files.items()):
        try:
            entries: object = tomllib.loads(text).get(ALLOWANCE_TABLE, [])
        except tomllib.TOMLDecodeError as error:
            errors.append(f"{file} is not valid TOML: {error}")
            continue
        if not isinstance(entries, list) or not entries:
            errors.append(f"{file} holds no [[{ALLOWANCE_TABLE}]] entries")
            continue
        for entry in entries:
            cap: object = entry.get("cap")
            lines: object = entry.get("lines")
            reason: object = entry.get("reason")
            if cap not in caps:
                errors.append(f"{file} names {cap!r}, which no Rust {CAP_KEY} override caps")
            elif not isinstance(lines, int) or isinstance(lines, bool) or lines <= 0:
                errors.append(f"{file} gives {cap} {lines!r} lines; give a positive whole number")
            elif not isinstance(reason, str) or not reason.strip():
                errors.append(f"{file} gives no reason for growing {cap}")
            else:
                allowances.append(Allowance(file=file, cap=cap, lines=lines, reason=reason))
    return tuple(allowances), tuple(errors)


def raised_caps(*, caps: dict[str, int], allowances: tuple[Allowance, ...]) -> dict[str, int]:
    """Each cap raised by the allowances that name it."""
    raised: dict[str, int] = dict(caps)
    for allowance in allowances:
        raised[allowance.cap] += allowance.lines
    return raised
