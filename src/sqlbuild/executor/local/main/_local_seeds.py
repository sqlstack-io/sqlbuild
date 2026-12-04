"""Seeds a local test or scenario loads from their project files instead of the warehouse."""

from __future__ import annotations

from sqlbuild.executor.local._helpers import seeds
from sqlbuild.executor.local._helpers.seeds import load_local_seed as load_local_seed
from sqlbuild.executor.local._helpers.seeds import seed_columns as seed_columns
from sqlbuild.executor.local.models import LocalRefusal, LocalSeed, LocalSeedCast


def local_seed_cast(
    *, seed: LocalSeed, text_table: str, dialect: str | None, time_zone: str | None, help: str
) -> LocalSeedCast | tuple[LocalRefusal, ...]:
    """SQL typing `text_table` as the seed's declared columns, or why it can't load locally."""

    return seeds.local_seed_cast(
        seed=seed, text_table=text_table, dialect=dialect, time_zone=time_zone, help=help
    )
