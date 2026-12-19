MODEL (
  description "Orders still open, filtered on the enum-typed status with bare strings.",
  contract enforced,
  columns (
    order_id (type NUMBER),
    status (type order_status),
  ),
);

SELECT order_id, status
FROM __ref("orders")
WHERE status IN ('PLACED', 'SHIPPED')
