MODEL (description "Number of delivery columns", database orders, schema reports);
SELECT @py.column_count("delivery_fields") AS total
