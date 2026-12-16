# Many Python assets sharing one edited helper

`score_orders` calls `rate_table` in `python/nodes/shared/rates.py`. Tests copy the asset many
times and grow the table to thousands of rows, then change every rate after the first build, so
every copy's Python identity changes through the same helper. Shown line by line, each copy's
change repeats the whole table; a location's plan of what changed must still fit, giving each
copy's changed modules and line counts in place of the lines.
