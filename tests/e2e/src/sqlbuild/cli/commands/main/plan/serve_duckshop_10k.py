"""Serve the synced 10K-model DuckShop location to the UI's timed preview guard.

Run it as a module from the repository root, with a directory and the UI preview's origin:
    python -m tests.e2e.src.sqlbuild.cli.commands.main.plan.serve_duckshop_10k DIR ORIGIN

Generates the project under `DIR`, syncs a warehouse that built every model with one in a
hundred edited since, and serves the location behind a control server that trusts the UI preview at
`ORIGIN` to sign in one admin. Once the location is ready it prints one JSON line naming the
server's URL and that admin, then serves until its standard input closes.
"""

import json
import os
import subprocess
import sys
from pathlib import Path

from tests.e2e.src.sqlbuild.cli.commands.main.plan.helpers import (
    calibrated_duckshop_10k,
    mirror_synced_state,
    served_duckshop_location,
    synced_state_batches,
)

#: The admin the UI preview signs every request in as.
PREVIEW_PERSON: str = "previewer"


def provision_admin(control: Path) -> str:
    """Create the admin in a new SQLite control store under `control`; its principal ID."""
    control.mkdir(parents=True)
    environment: dict[str, str] = os.environ.copy()
    environment.pop("SQLBUILD_CONTROL_DATABASE_URL", None)
    created: subprocess.CompletedProcess[str] = subprocess.run(
        (
            str(Path(sys.executable).with_name("sqb")),
            "admin",
            "create-user",
            PREVIEW_PERSON,
            "--json",
        ),
        cwd=control,
        env=environment,
        capture_output=True,
        text=True,
        check=True,
        timeout=60,
    )
    principal: str = json.loads(created.stdout)["principal_id"]
    return principal


def trusting_config(directory: Path, ui_origin: str, principal: str) -> Path:
    """A server config that trusts the UI preview at `ui_origin` to sign in the admin."""
    config: Path = directory / "server.toml"
    config.write_text(
        f'[trusted_proxy]\norigin = "{ui_origin}"\n\n'
        f'[trusted_proxy.identities]\n{PREVIEW_PERSON} = "{principal}"\n'
    )
    return config


def main(directory: Path, ui_origin: str) -> None:
    with calibrated_duckshop_10k(directory / "calibrated") as (project, capture, published):
        batches: dict[str, list[dict[str, object]]] = synced_state_batches(
            (published, capture), directory / "synced_state.json", 1.0
        )
    served_directory: Path = directory / "served"
    principal: str = provision_admin(served_directory / "control")
    config: Path = trusting_config(served_directory, ui_origin, principal)
    with served_duckshop_location(
        served_directory, project, server_arguments=("--config", str(config))
    ) as served:
        mirror_synced_state(served, batches)
        print(
            json.dumps({"server_url": served.api.url, "person": PREVIEW_PERSON}),
            flush=True,
        )
        _ = sys.stdin.read()


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2])
