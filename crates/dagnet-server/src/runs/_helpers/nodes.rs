use dagnet_store::store::models::ControlTransaction;
pub(crate) fn node_list(transaction: &ControlTransaction) -> &'static str {
    if transaction.is_postgres() {
        "SELECT jsonb_array_elements_text($2) AS node_key"
    } else {
        "SELECT value AS node_key FROM json_each($2)"
    }
}
