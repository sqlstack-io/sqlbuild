# A file column kept beside a partition column it differs from only in case

`orders.yml` loads `orders/` with no partition columns. Its first file holds both `ORDER_DATE` and
`order_date`, so the table gets them as `order_date` and `order_date_1`. `partitioned_orders.yml`
then adds the partition column `order_date` and declares `ORDER_DATE` as `BIGINT`. Because the
earlier load named both, the files' `ORDER_DATE` is kept beside the partition's. A newer file holds
`ORDER_DATE` as a double, which `BIGINT` doesn't hold, so `sqb plan` must fail and name the earlier
file whose type differs from the newer files', as it does for any other column, with or without the
declared type. Tests copy these files into a DuckDB project and write the files with pyarrow:
`order_date=2026-01-01/a.parquet` with `id`, `ORDER_DATE` (int64) and `order_date` (text) before the
first load, and `order_date=2026-01-02/b.parquet` with `id` and `ORDER_DATE` (double) after it.
