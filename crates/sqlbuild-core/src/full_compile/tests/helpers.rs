/// `count` edited model paths, `sql/models/orders_1.sql` onwards.
pub(super) fn edited(count: usize) -> Vec<String> {
    (1..=count)
        .map(|index| format!("sql/models/orders_{index}.sql"))
        .collect()
}
