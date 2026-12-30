MODEL (description "Order phases named in declarations", constants (_phase "@@phase"));

WITH items AS (SELECT PARSE_JSON('{}') AS doc, 'PLACED' AS stage),
@sql.filter_phase(items)
SELECT 'PLACED' AS label, @py.phase_name() AS selected_phase, @sql.phase_flag(stage)
FROM filtered
WHERE doc:stage::VARCHAR = @const("_phase")
  AND doc:stage::VARCHAR = @enum("order_status").PLACED
  AND stage = @sql.current_phase()
  AND @sql.is_placed(stage)
  AND @sql.is_placed(doc:stage::VARCHAR)
  AND @sql.matches_default(doc:stage::VARCHAR, 'PLACED', @const("_phase"))
  AND NOT @sql.not_placed(stage)
