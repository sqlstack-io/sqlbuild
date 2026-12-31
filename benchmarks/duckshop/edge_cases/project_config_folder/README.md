# A project split into its configuration folder

`sqlbuild_project.toml` names `config_dir = "config"` and keeps only the project's name, adapter,
default target and connection. Its targets live in `config/targets/`, one file each, with `prod` in
a subfolder. Its defaults live in `config/defaults.toml`, and its rules in `config/rules/`, where
both files add to `rule_ignores`: each ignores the missing-tests finding on one model, so the
build passes only when the entries of both files are joined.

A build on `dev` writes `orders` and `order_totals` as tables in `dev_shop`, and a plan for `prod`
targets `prod_shop`, as the same project written as one file does.
