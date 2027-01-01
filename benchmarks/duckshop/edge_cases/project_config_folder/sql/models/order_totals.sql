MODEL (description 'Order totals.');

SELECT SUM(amount) AS total_amount FROM __ref("orders")
