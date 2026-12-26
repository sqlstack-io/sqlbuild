from pathlib import Path


def write(path: Path, text: str) -> None:
    """Write `text` to `path`, creating its directories."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
