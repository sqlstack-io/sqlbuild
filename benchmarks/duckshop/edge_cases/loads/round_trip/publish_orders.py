"""An asset that moves the finished export into the folder the load reads."""

from pathlib import Path

from python.nodes.export_orders.asset import export_orders

from sqlbuild.assets import asset


@asset(depends_on=[export_orders])
def publish_orders(ctx):
    """Move outbox/orders.csv into ready/."""

    project: Path = next(
        folder
        for folder in Path(__file__).resolve().parents
        if (folder / "sqlbuild_project.toml").exists()
    )
    landing: Path = project.parent / "landing"
    (landing / "ready").mkdir(parents=True, exist_ok=True)
    (landing / "outbox" / "orders.csv").replace(landing / "ready" / "orders.csv")
