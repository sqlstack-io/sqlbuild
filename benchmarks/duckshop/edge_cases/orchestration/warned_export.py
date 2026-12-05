"""An export that reads staged orders by a table name it builds at run time instead of
`ctx.relation()`, so it builds with a warning (P008) and its member ends warn."""

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(description="Exports staged orders.", depends_on=model("stg_orders"))
def export_staged(ctx):
    table = "_".join(("stg", "orders"))
    ctx.query("SELECT amount FROM " + table).fetchall()
