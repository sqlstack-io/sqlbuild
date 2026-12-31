MACRO (
  description "Amount with an optional adjustment",
  arguments (amount BIGINT, adjustment BIGINT DEFAULT @sql.total(1)),
  returns BIGINT,
);

@amount + @adjustment
