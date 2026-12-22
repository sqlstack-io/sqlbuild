use crate::runs::_helpers::retries::selection_of;
use crate::runs::constants::RETRY_ACTOR;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeSet;
use uuid::Uuid;
/// The selections of the automatic retries that led to `run_id`, from itself back: how many retries each node has used is how many of them, from the first, select it.
pub async fn retry_chain(
    mut transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<BTreeSet<String>>), ControlError> {
    let mut chain: Vec<BTreeSet<String>> = Vec::new();
    let mut current = Some(run_id);
    while let Some(run_id) = current
        .take()
        .filter(|_| chain.len() <= usize::from(u8::MAX))
    {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT requested_by, rerun_of_run_id, selection_json FROM {prefix}runs WHERE run_id=$1",
            vec![Parameter::Id(run_id)],
        )
        .await?;
        let Some(row) = rows
            .first()
            .filter(|row| row["requested_by"] == RETRY_ACTOR)
        else {
            break;
        };
        chain.push(selection_of(&row["selection_json"])?);
        current = row["rerun_of_run_id"]
            .as_str()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
    }
    Ok((transaction, chain))
}
