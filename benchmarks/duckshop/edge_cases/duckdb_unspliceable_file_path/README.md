# DuckDB file path built by an expression

`orders_from_built_path` reads a file whose path it builds with `||`, so SQLBuild can't resolve it
from the project directory, and compile stops with `P030` at the path.
