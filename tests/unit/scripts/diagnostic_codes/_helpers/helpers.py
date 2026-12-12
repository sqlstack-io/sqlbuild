from scripts.diagnostic_codes.models import CodeDefinition


def defined(code: str, name: str, location: str) -> CodeDefinition:
    """A constant named `name` holding `code` at `location`."""
    return CodeDefinition(code=code, name=name, location=location)


def row(code: str, location: str) -> CodeDefinition:
    """A docs code table row for `code` at `location`."""
    return CodeDefinition(code=code, name="", location=location)
