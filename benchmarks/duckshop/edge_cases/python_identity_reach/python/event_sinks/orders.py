"""Record run events without subscribing to compile invocations."""

from pathlib import Path

from sqlbuild.event_sinks import LifecycleEvent, lifecycle_event_sink


@lifecycle_event_sink(name="orders", event_kinds={"run"})
def orders(event: LifecycleEvent) -> None:
    """Write each delivered event type to the project log."""
    log = Path(__file__).parents[2] / "logs" / "orders.log"
    log.parent.mkdir(exist_ok=True)
    with log.open("a", encoding="utf-8") as stream:
        stream.write(f"{event.event_type}\n")
