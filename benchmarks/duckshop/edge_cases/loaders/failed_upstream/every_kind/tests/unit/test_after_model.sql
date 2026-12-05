TEST();

WITH
__ref__broken_model AS (
  SELECT 1 AS id
),
__expected__after_model AS (
  SELECT 1 AS id
)
SELECT 1
