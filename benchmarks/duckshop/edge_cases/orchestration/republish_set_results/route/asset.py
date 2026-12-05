"""Carrier routes, whose discovery fails while the carrier's feed is down."""

import json
import os
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.discovery import Discovered, Item, discover


@discover
def carrier_routes() -> Discovered:
    """Carrier routes; reading them fails while the carrier's feed is down."""
    routes = json.loads((Path(os.environ["DUCKSHOP_REPUBLISH_INPUTS"]) / "routes.json").read_text())
    if routes["down"]:
        raise RuntimeError("the carrier feed is down")
    return Discovered(items=(Item(id="north"),), tags={"region": routes["region"]})


@asset(for_each=carrier_routes)
def route(ctx: AssetContext) -> None:
    """Plan one route."""
