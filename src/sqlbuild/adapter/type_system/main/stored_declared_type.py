"""The type a warehouse stores for a declared column type."""

from sqlbuild.adapter.type_system.constants import BARE_TEXT_DECLARATIONS, STORED_TEXT_BASES


def stored_declared_type(*, declared: str, bare_text_type: str | None, stored: str | None) -> str:
    """The text type `stored` holds for a length-less text declaration, else what it creates."""

    if bare_text_type is None:
        return declared
    name: str = declared.strip().upper()
    if name in BARE_TEXT_DECLARATIONS:
        if stored is None:
            return bare_text_type
        return stored if _base(stored) in STORED_TEXT_BASES else declared
    if stored is not None and name.lower() in STORED_TEXT_BASES and _base(stored) == name.lower():
        return stored
    return declared


def _base(type_name: str) -> str:
    return type_name.split("(", 1)[0].strip().lower()
