# Semantic shop

A shop that sells on the web and in its stores, with its semantics declared in `MODEL()` headers:
orders with ship-to and bill-to addresses, order lines, refunds, web sessions, stores, products,
regions, and customers whose plan changes over time.

- `customer_plans` is a snapshot built from the billing system's plan history
  (`historical_input changes`), so orders join the plan each customer had when ordering.
- `orders` names its two foreign keys to `addresses` as `ship_to` and `bill_to`.
- Headers declare sums, distinct counts, ratios and time shifts: a year earlier, year to date, a
  28-day rolling window and a running total.
- `semantic/metrics.toml` adds metrics across models, channel and total shares, an average of daily
  revenue, and revenue since the first day of the month through a hidden shifted metric. `semantic/views/` declares five views; `sales` is exported to `bi_exports.sales`, and
  `regional_sales` shows each caller only their own region.
- `dim_dates` is the time spine, one row per day from 2023 to 2026.

The seeds are 24 months of generated orders, 420 customers and 706 plan versions.

Headers have no median, percentile or non-additive aggregation, and SQLMetric declares those only on
a model, so this project leaves out the median and 90th percentile order values and daily
inventory. Conversion metrics are left out too, because semantic files don't declare them. A header
names only its default time dimension, so `products.launched_at` and `stores.opened_at` are plain
dimensions here rather than time dimensions.
