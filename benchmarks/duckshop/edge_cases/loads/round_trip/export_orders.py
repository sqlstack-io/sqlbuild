"""An asset that reads the prepared order and writes it to the outbox."""

from pathlib import Path

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("prepare_orders"))
def export_orders(ctx):
    """Write the prepared order id to outbox/orders.csv beside the project directory."""

    relation = ctx.relation(model("prepare_orders"))
    (order_id,) = ctx.query(f"SELECT id FROM {relation}").fetchone()
    project: Path = next(
        folder
        for folder in Path(__file__).resolve().parents
        if (folder / "sqlbuild_project.toml").exists()
    )
    outbox: Path = project.parent / "landing" / "outbox"
    outbox.mkdir(parents=True, exist_ok=True)
    (outbox / "orders.csv").write_text(f"id\n{order_id}\n")
