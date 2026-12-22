MODEL (description "Numeric var values, read back with their warehouse types.", materialized table);

SELECT @@tiny AS tiny, @@huge AS huge, @@large AS large, @@whole AS whole
