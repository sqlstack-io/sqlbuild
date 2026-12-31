MODEL (description 'Orders read from a web path built with concat.', materialized view);

SELECT * FROM read_json(concat('https://example.com/', 'orders.json'))
