MACRO (description "Order flag", arguments (stage VARCHAR));
SELECT CASE WHEN @stage = 'PLACED' THEN 1 ELSE 0 END AS flag
