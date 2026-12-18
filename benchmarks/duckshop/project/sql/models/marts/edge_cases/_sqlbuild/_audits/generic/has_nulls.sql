AUDIT ();

-- The column holds at least @minimum_rows NULLs, such as rows whose cursor is NULL that a model's
-- first build must keep.
WITH counted AS (
  SELECT COUNT(*) AS null_count
  FROM @relation
  WHERE @column IS NULL
),

final AS (
  SELECT c.null_count
  FROM counted AS c
  WHERE c.null_count < @minimum_rows
)

SELECT *
FROM final
