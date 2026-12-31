"""A provider with an explicit name unrelated to its module."""

from sqlbuild.providers import Provider


class Dispatch(Provider):
    """Deliver order confirmations."""

    provider_name = "confirmations"
