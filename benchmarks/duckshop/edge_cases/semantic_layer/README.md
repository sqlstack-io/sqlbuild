# Semantic layer

Models whose `MODEL()` headers declare `semantic (...)` blocks: a dimension, a snapshot whose
unique key becomes a point-in-time entity, a fact table with aggregations, a ratio and a shifted
metric, and a fact table with two foreign keys to one model, each named in `entities`.

`semantic/` adds metrics across models (a ratio of two models' metrics and a share of total) and a
curated view with a default filter and a row-level rule. `[semantic] time_spine` names
`dim_dates`, one row per day.
