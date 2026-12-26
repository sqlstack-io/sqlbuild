# A Python asset's identity reaches its helpers

`orders_export` calls `export_format` from `python/nodes/helpers/formats.py`, so its version hash
covers that file and an edit to the helper replans the asset. It also reads `settings.region`, a
property that raises until the export runs; the compile skips that reference instead of failing.

Tests copy the project into a folder named `env`, which is also a common virtualenv name. Only
folders below the project, such as `.venv` or `site-packages`, are left out of the identity, so the
helper still counts.
