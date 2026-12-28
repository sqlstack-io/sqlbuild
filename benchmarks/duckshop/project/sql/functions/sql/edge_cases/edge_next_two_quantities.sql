FUNCTION (
  description 'Advance an order quantity two steps by calling edge_next_quantity twice.',
  tags [edge_case],
  arguments (quantity INTEGER),
  returns INTEGER,
);

-- A function calling a function: a local test creates edge_next_quantity's macro first.
__udf("edge_next_quantity")(__udf("edge_next_quantity")(quantity))
