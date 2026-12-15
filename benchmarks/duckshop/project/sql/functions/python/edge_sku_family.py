from sqlbuild.functions import udf


@udf(
    arguments={"sku": "VARCHAR"},
    returns="VARCHAR",
    runtime_version="3.12",
    tags=["edge_case"],
)
def main(sku: str | None) -> str:
    """A SKU's family, the part before its first hyphen in upper case; 'UNKNOWN' without one.

    It declares the Python the local test runs use, so scenarios and unit tests that call it run it
    in DuckDB instead of on the warehouse.
    """
    if sku is None or "-" not in sku:
        return "UNKNOWN"
    return sku.split("-", 1)[0].strip().upper() or "UNKNOWN"
