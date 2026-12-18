"""The type a warehouse stores for a declared column type."""

from sqlbuild.adapter.type_system.constants import BARE_TEXT_DECLARATIONS


def stored_declared_type(*, declared: str, bare_text_type: str | None, stored: str | None) -> str:
    """`bare_text_type` for bare VARCHAR, STRING or TEXT unless `stored` holds another type."""

    if bare_text_type is None or declared.strip().upper() not in BARE_TEXT_DECLARATIONS:
        return declared
    if stored is not None and _base(stored) != _base(bare_text_type):
        return declared
    return bare_text_type


def _base(type_name: str) -> str:
    return type_name.split("(", 1)[0].strip().lower()
