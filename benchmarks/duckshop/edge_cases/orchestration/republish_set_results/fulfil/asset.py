"""The fulfilment plan's steps, tagged with the release that wrote them."""

import json
import os
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.discovery import Discovered, Item, discover


@discover
def fulfilment_plan() -> Discovered:
    """Steps of the fulfilment plan, tagged with the release that wrote it."""
    plan = json.loads((Path(os.environ["DUCKSHOP_REPUBLISH_INPUTS"]) / "plan.json").read_text())
    return Discovered(
        items=tuple(Item(id=step) for step in plan["steps"]), tags={"release": plan["release"]}
    )


@asset(for_each=fulfilment_plan)
def fulfil(ctx: AssetContext) -> None:
    """Run one step."""
