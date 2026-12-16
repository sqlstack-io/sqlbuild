"""An asset that notes the cursor window it receives, which no definition can show it reads."""

import os
import pathlib

from sqlbuild.assets import AssetContext, asset


@asset(description="Note the refund window this run covers.")
def refund_window(ctx: AssetContext) -> None:
    with pathlib.Path(os.environ["WINDOWS_FILE"]).open("a") as windows:
        windows.write(f"{ctx.start_cursor_int}|{ctx.end_cursor_int}\n")
