# Two loads written three ways

`shop.yml` lists two files loads, `orders` and `customers`, under `loads:` and shares their
connection, format and write strategy through `load_defaults`. `orders.yml` and `customers.yml`
declare the same two loads with `load:`, one per file, and `crm_customers.yml` is `customers` alone
as a one-entry `loads:` list. Each load must build, fail and be selected on its own, and moving a
load between these files must keep its table and state: after a build, rewriting the project from
one layout to another plans every load as up to date and appends no rows again. Tests copy these
files into a DuckDB project whose landing folder, with `orders/` and `customers/` CSV files, sits
beside the project directory.
