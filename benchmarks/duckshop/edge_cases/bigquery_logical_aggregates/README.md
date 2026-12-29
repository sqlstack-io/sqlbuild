# BigQuery logical aggregates

`events` holds three events of two entities, each with an `is_active` flag. `entities_ever_active`,
`entities_always_active` and `entities_active_events` group the events by entity and aggregate the
flag with `logical_or`, `logical_and` and `countif`.

Every model compiles as BigQuery with nothing connected. Each function counts as an aggregate, so
its column traces to `is_active` as an aggregation. A model that selects `is_active` without grouping
or aggregating it is still refused; the E2E adds that model to a copy of the project.
