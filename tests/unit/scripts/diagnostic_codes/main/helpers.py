from pathlib import Path


def write_files(root: Path, files: dict[str, str]) -> None:
    """Write each relative path's text under `root`."""
    for relative_path, text in files.items():
        path: Path = root / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
