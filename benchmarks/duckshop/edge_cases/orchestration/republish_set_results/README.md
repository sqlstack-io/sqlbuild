Two discover sets a republish reports on, each in its own unit folder as a project lays them out:

- `fulfil/asset.py`: `fulfilment_plan`, whose `release` tag a deploy changes.
- `route/asset.py`: `carrier_routes`, whose discovery fails while its feed is down, so it keeps its
  last good items and their old tags.

Both read JSON files from the directory `DUCKSHOP_REPUBLISH_INPUTS` names: `plan.json`
(`steps`, `release`) and `routes.json` (`down`, `region`).
