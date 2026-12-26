# Audit edits on an incremental model with no input rows

`stg_refunds` appends refunds by `load_id` from `raw.refunds`, which tests create empty, and checks
`refund_id` with the SQL generic audit `refund_below_limit`. While its cursor input has no rows, a
build leaves the table as it is and still runs the audit. Tests edit the audit body: the next
`--changed` build reruns `stg_refunds` for its checks, and the one after runs nothing.
