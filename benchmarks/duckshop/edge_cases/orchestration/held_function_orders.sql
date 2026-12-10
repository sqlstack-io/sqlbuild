MODEL (description 'Orders doubled by a function another run holds: the run building them waits for the function, then creates it and builds within seconds of its release.');
SELECT __udf("order_double")(amount) AS amount FROM __ref("orders")
