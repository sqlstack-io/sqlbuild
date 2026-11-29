# A load that runs after other nodes

`shop.yml` declares a files load whose `depends_on` names an asset and a model. The asset,
`export_orders.py`, writes the file the load reads, so a build is correct only when the asset
finishes before the load starts. `failing_export_orders.py` is the same asset failing, which must
skip the load and `order_names`, the model that reads it. `failing_landed_orders.py`, with its
source in `landed_orders.yml`, is a failing loader the load can depend on instead, with the same
effect. Tests copy these files into a DuckDB project whose landing folder sits beside the project
directory.
