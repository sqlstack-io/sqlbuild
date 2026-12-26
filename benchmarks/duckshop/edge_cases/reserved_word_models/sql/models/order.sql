MODEL (
  description 'Order ids, in a view named by a clause keyword.',
  materialized view,
);

SELECT i.id FROM __ref("inner") AS i
