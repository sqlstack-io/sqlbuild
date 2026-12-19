# An incremental decimal that needs more room

`sql/models/arrivals.sql` appends a decimal literal, so its first build stores `amount` as the
smallest decimal that holds `1.5`, `DECIMAL(2,1)`.

Tests then rewrite the literal, for example to `12.25`, and build again. The new rows need more
integer digits and a wider scale, so the stored column widens to `DECIMAL(4,2)` and keeps the first
build's rows, under `ignore`, `append_new_columns` and `sync_all_columns` alike. The column never
narrows when later values are smaller, `fail` still stops the build, a widening past 38 digits is
refused rather than rounded, and a column declared with a `type` keeps that type.
