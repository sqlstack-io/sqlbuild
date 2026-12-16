# Cross-table audit gates

A singular audit over two tables that don't read each other: `orders_have_customers` checks every
order's customer exists. `customer_ltv` is built from both checked tables, so a failing
error-severity audit holds it and `ltv_report` back. `order_summary` reads only `orders` and still
publishes, and so do the checked tables themselves.
