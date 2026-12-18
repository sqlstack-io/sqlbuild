"""Compare the native module's exported function count with its committed ratchet."""

from __future__ import annotations

from scripts.native_stub.constants import NATIVE_MODULE, POLICY_FILE, RATCHET_KEY


def function_ratchet_errors(*, exported: int, ratchet: object) -> tuple[str, ...]:
    """Errors when the exported function count differs from the committed `ratchet`."""
    if isinstance(ratchet, bool) or not isinstance(ratchet, int) or ratchet < 0:
        return (f"{POLICY_FILE} must set {RATCHET_KEY} to a non-negative integer.",)
    if exported > ratchet:
        return (
            f"{NATIVE_MODULE} exports {exported} functions ({POLICY_FILE} {RATCHET_KEY}: "
            f"{ratchet}). Reach the behaviour through an existing entry point, or raise "
            f"{RATCHET_KEY} with a stated reason.",
        )
    if exported < ratchet:
        return (
            f"{NATIVE_MODULE} exports {exported} functions; "
            f"set {RATCHET_KEY} = {exported} in {POLICY_FILE}.",
        )
    return ()
