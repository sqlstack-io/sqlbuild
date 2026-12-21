MODEL (
  description 'One row per order, web or store.',
  materialized table,
  columns (
    order_id (type BIGINT, key primary),
    customer_id (type BIGINT, references (to __ref("customers"), field "customer_id")),
    store_id (type BIGINT, references (to __ref("stores"), field "store_id")),
    ship_address_id (type BIGINT, references (to __ref("addresses"), field "address_id")),
    bill_address_id (type BIGINT, references (to __ref("addresses"), field "address_id")),
    ordered_at (type TIMESTAMP),
    channel (type VARCHAR),
    status (type VARCHAR),
    net_amount (type DECIMAL(12, 2)),
    discount_amount (type DECIMAL(12, 2)),
    shipping_amount (type DECIMAL(12, 2)),
  ),
  keys (
    foreign [
      (columns [customer_id], to __ref("customer_plans"), fields [customer_id]),
    ],
  ),
  semantic (
    default_time_dimension ordered_at (granularity day),
    entities (
      ship_to (column ship_address_id),
      bill_to (column bill_address_id),
    ),
    dimensions (
      channel (description "web or store"),
      status (description "completed, returned or cancelled"),
      is_discounted (expr "discount_amount > 0"),
    ),
    metrics (
      revenue (agg sum, expr net_amount, filter "status <> 'cancelled'", description "Net order value, cancelled orders excluded"),
      gross_revenue (agg sum, expr "net_amount + discount_amount", filter "status <> 'cancelled'"),
      shipping_revenue (agg sum, expr shipping_amount, filter "status <> 'cancelled'"),
      order_count (agg count_distinct, expr order_id, filter "status <> 'cancelled'"),
      ordering_customers (agg count_distinct, expr customer_id, filter "status <> 'cancelled'"),
      customers_ordering (agg count_distinct, expr customer_id, description "Customers placing any order, cancelled or not"),
      average_order_value (expr "revenue / order_count"),
      discount_rate (expr "1 - revenue / gross_revenue"),
      revenue_last_year (metric revenue, time_shift "-1 year"),
      revenue_yoy_growth (expr "(revenue - revenue_last_year) / revenue_last_year"),
      repeat_customer_revenue (agg sum, expr net_amount, filter "status <> 'cancelled' AND customers__orders.order_count >= 3", description "Revenue from customers with at least three orders over all time"),
      weekday_revenue (agg sum, expr net_amount, filter "status <> 'cancelled' AND EXTRACT(isodow FROM metric_time__day) <= 5", description "Revenue of orders placed Monday to Friday"),
      revenue_ytd (metric revenue, time_shift ytd),
      revenue_rolling_28d (metric revenue, time_shift "rolling 28 days"),
      revenue_to_date (metric revenue, time_shift cumulative),
      revenue_at_month_start (metric revenue, time_shift "start of month"),
      revenue_since_month_start (expr "revenue - revenue_at_month_start", description "Each day's revenue less the revenue of its month's first day"),
    ),
  ),
);

SELECT *
FROM __seed("raw_orders")
