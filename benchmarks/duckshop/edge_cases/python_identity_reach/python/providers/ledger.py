"""Write the order sink's delivery log."""

from pathlib import Path

from sqlbuild.providers import Provider


class OrderLedger(Provider):
    """Record the event types delivered to the order sink."""

    def record(self, event_type: str) -> None:
        log = Path(__file__).parents[2] / "logs" / "orders.log"
        log.parent.mkdir(exist_ok=True)
        with log.open("a", encoding="utf-8") as stream:
            stream.write(f"{event_type}\n")
