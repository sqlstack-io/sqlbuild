from sqlbuild.providers import Provider


class TeamChat(Provider):
    """Posts notes to the data team's chat channel."""

    channel: str = "#data-alerts"

    def post(self, message: str) -> None:
        print(f"[{self.channel}] {message}")
