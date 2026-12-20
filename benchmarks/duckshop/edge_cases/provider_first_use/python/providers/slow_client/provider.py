from pathlib import Path
from time import sleep

from sqlbuild.providers import Provider


class SlowClient(Provider):
    """A client that takes half a second to construct, so parallel first uses overlap."""

    provider_first_use_marker: str = "provider_first_use.log"

    def __init__(self, **data: object) -> None:
        super().__init__(**data)
        sleep(0.5)

    def setup(self, ctx: object) -> None:
        self.mark("setup")

    def teardown(self) -> None:
        self.mark("teardown")

    def mark(self, label: str) -> None:
        with Path(self.provider_first_use_marker).open("a", encoding="utf-8") as marker:
            marker.write(f"{label}:{id(self)}\n")
