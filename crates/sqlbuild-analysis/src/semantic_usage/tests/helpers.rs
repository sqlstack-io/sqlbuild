use sqlbuild_sql_walk::direct_uses::models::UsageTable;

/// The relations every semantic use test reads.
pub(crate) fn tables() -> Vec<UsageTable> {
    let table = |name: &str, columns: &[&str]| UsageTable {
        name: name.to_owned(),
        columns: columns.iter().map(|column| (*column).to_owned()).collect(),
    };
    vec![
        table("orders", &["order_id", "customer_id", "status", "amount"]),
        table("customers", &["customer_id", "region"]),
    ]
}
