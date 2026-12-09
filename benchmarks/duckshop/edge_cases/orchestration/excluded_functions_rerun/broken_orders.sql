MODEL (description 'Doubled orders, which fail until the warehouse input is ready.', materialized table);
WITH source(value) AS (VALUES ('invalid'))
SELECT __udf("order_double")(
    CASE
        WHEN EXISTS (
            SELECT 1 FROM information_schema.tables WHERE table_name = 'retry_ready'
        ) THEN 17
        ELSE CAST(value AS INTEGER)
    END
) AS amount
FROM source
