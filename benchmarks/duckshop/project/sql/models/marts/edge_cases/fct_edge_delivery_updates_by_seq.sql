MODEL (
  description """
    Delivery updates appended by load sequence. The first build keeps updates whose sequence is
    missing, as a full refresh does; later runs never pick such updates up.
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy append,
  cursor _seq,
  cursor_type integer,
);

SELECT
  u.delivery_id,
  u.delivery_status,
  u._seq
FROM __source("edge__delivery_updates") AS u
