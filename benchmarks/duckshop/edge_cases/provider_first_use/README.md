# Parallel assets that first use one slow provider

`python/providers/slow_client/` holds `SlowClient`, a provider that takes half a second to
construct. Three assets, `export_orders`, `export_customers` and `export_products`, inject it and
have no dependencies, so a build with `--concurrency 4` starts them together and all three ask for
the provider while it is still being constructed.

Each use, setup and teardown appends a line with the instance's id to the file named by
`PROVIDER_FIRST_USE_MARKER`. Tests build the project and expect every asset to succeed, one
instance, one setup before the three uses, and one teardown after them.
