"""An export that calls a project helper and reads a setting only its run can resolve."""

from python.nodes.helpers.formats import export_format

from sqlbuild.assets import asset
from sqlbuild.refs import model


class ExportSettings:
    """Settings whose region the location provides when the export runs."""

    @property
    def region(self):
        """The export region, unknown while the project compiles."""
        raise RuntimeError("the export region is set when the export runs")


settings = ExportSettings()


@asset(depends_on=model("orders"), description="Orders export file.", group="exports")
def orders_export(ctx):
    if ctx is None:
        return settings.region.upper()
    return ctx.result(materialized=True, metadata={"format": export_format()})
