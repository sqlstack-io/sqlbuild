TEST (name "rpt_edge_default_precisions__keeps_times_whichever_way_the_default_is_spelt");

WITH __ref__stg_edge_gateway_callbacks AS (
  SELECT
    'CB-01'::VARCHAR AS callback_id,
    '2026-03-01 10:15:00.123456789'::TIMESTAMP_NTZ(9) AS event_at_ns,
    '2026-03-01 10:15:00'::TIMESTAMP_NTZ AS local_wall_time,
    '2026-03-01 10:15:00 +05:45'::TIMESTAMP_TZ AS event_at
),

__expected__rpt_edge_default_precisions AS (
  SELECT
    'CB-01'::VARCHAR AS callback_id,
    '2026-03-01 10:15:00.123456789'::TIMESTAMP_NTZ(9) AS event_at_ns,
    '2026-03-01 10:15:00'::TIMESTAMP_NTZ AS local_wall_time,
    '2026-03-01 10:15:00 +05:45'::TIMESTAMP_TZ AS event_at
)

SELECT 1
