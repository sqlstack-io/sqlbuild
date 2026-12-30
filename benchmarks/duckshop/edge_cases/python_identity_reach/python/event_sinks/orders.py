"""Record run events without subscribing to compile invocations."""

from python.providers.ledger import OrderLedger

from sqlbuild.event_sinks import LifecycleEvent, lifecycle_event_sink


@lifecycle_event_sink(name="orders", event_kinds={"run"})
def orders(event: LifecycleEvent, order_ledger: OrderLedger) -> None:
    """Write each delivered event type to the project log."""
    order_ledger.record(event.event_type)
