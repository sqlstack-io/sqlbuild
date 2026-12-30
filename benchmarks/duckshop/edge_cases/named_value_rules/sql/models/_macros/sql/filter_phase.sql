MACRO (description "Filter orders", arguments (src RELATION (stage VARCHAR)));
WITH filtered AS (SELECT * FROM @src WHERE stage = 'PLACED')
