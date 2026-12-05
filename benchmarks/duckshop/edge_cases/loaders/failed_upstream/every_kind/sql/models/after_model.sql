MODEL (description "A model reading the broken one.", materialized table);

SELECT id FROM __ref("broken_model")
