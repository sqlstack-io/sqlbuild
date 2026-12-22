"""The export writing straight into the folder the load reads."""

from pathlib import Path

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("prepare_orders"))
def export_orders(ctx):
    """Write the prepared order id to ready/orders.csv beside the project directory."""

    relation = ctx.relation(model("prepare_orders"))
    (order_id,) = ctx.query(f"SELECT id FROM {relation}").fetchone()
    project: Path = next(
        folder
        for folder in Path(__file__).resolve().parents
        if (folder / "sqlbuild_project.toml").exists()
    )
    ready: Path = project.parent / "landing" / "ready"
    ready.mkdir(parents=True, exist_ok=True)
    (ready / "orders.csv").write_text(f"id\n{order_id}\n")
