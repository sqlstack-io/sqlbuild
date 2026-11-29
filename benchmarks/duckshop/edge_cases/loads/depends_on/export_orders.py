"""An asset that writes the file its load reads, so the load must run after it."""

from pathlib import Path

from sqlbuild.assets import asset


@asset()
def export_orders(ctx):
    """Export one order into the landing folder beside the project directory."""

    project: Path = next(
        folder
        for folder in Path(__file__).resolve().parents
        if (folder / "sqlbuild_project.toml").exists()
    )
    landing: Path = project.parent / "landing" / "orders"
    (landing / "2.csv").write_text("id,name\n2,exported\n")
