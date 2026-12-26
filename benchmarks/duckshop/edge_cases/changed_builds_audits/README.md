# Audit edits under `--changed`

`stg_orders` checks `order_id` with the SQL generic audit `order_below_limit`. `stg_customers`
attaches the Python factory `customer_quality`, whose cases take their limit from the helper
`python/nodes/shared/limits.py`. Tests build once, then edit the audit body, the factory, the
helper, and a docstring alone. Each edit that changes a check reruns its model's build and audits
under `--changed`, without rerunning the models that read it; the docstring edit reruns nothing.
