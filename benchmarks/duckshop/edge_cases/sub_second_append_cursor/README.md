# An exclusive append cursor at a sub-second boundary

`raw_orders` holds timestamps finer than the models' `cursor_grain second`. Two append models with
`append_cursor_inclusive false` read it: `orders_from_source` straight from the source, and
`orders` through `order_copies`, a table built in the same run, so `orders` resolves its window when
it runs.

Tests start with one order at `00:00:00.5`, build, add an order at `00:00:00.7` in the same second,
and build again. Each model then holds both orders once: the second build starts just after
`00:00:00.5`, not at the start of its second, so it neither appends the first order again nor
skips the second.
