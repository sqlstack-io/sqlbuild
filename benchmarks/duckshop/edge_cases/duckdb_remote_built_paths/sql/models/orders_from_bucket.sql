MODEL (description 'Orders read from a bucket path built with format.', materialized view);

SELECT * FROM read_parquet(format('s3://orders-bucket/{}.parquet', 'orders'))
