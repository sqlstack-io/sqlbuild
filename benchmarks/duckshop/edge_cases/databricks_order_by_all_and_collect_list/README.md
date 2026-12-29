# Databricks collect_list and ORDER BY ALL

`events` holds three events of two entities, and `events_with_all` adds a column named `all`.
`event_ids_by_entity` groups the events by entity and collects their IDs with `collect_list`.
`events_ordered_by_all` orders `events` by `ORDER BY ALL`, and `events_ordered_by_all_column`
does the same over `events_with_all`.

Every model compiles as Databricks with nothing connected. `collect_list` counts as an aggregate,
so `event_ids` traces to `event_id` as an aggregation. With no column named `all`, `ORDER BY ALL`
orders by every selected column. When the table has a column named `all`, that column wins over the
keyword, as Spark resolves it, so the model orders by `events_with_all.all`. A model that orders a
self-join of `events_with_all` by `ALL` is refused, because both sides have `all` and the name is
ambiguous; the E2E adds that model to a copy of the project.
