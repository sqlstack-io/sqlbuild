//! A refused dry run says why, and which word of the command the refusal comes from when one word causes it.

use std::sync::Arc;

use crate::runs::_helpers::requests::past_runs::read_past_runs;
use crate::runs::_helpers::requests::prepared_calls::refused_word_off_worker;
use crate::runs::models::{AdhocCheck, AdhocCheckRequest, CommandLocation};
use crate::runs::types::PreparedPublication;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The dry run of a refused command; its word is located only when the person viewed the publication that refused it, read against the same past runs.
pub(in crate::runs) async fn refused_check(
    transaction: ControlTransaction,
    request: &AdhocCheckRequest,
    (prepared, viewing): (Option<&Arc<dyn PreparedPublication>>, bool),
    refusal: String,
) -> Result<(ControlTransaction, AdhocCheck), ControlError> {
    let (transaction, error_location): (ControlTransaction, Option<CommandLocation>) =
        match prepared.filter(|_| viewing) {
            Some(prepared) => {
                let ids = prepared.run_selector_ids(&request.command);
                let (transaction, past) =
                    read_past_runs(transaction, (request.location_id, &request.target), &ids)
                        .await?;
                let location = match past {
                    Ok(past) => {
                        refused_word_off_worker(prepared, &request.command, past, &refusal).await?
                    }
                    Err(_) => None,
                };
                (transaction, location)
            }
            None => (transaction, None),
        };
    Ok((
        transaction,
        AdhocCheck {
            snapshot_id: None,
            verb: None,
            selection: Vec::new(),
            write_set: Vec::new(),
            settings: Default::default(),
            variables: Vec::new(),
            permissions: Vec::new(),
            error: Some(refusal),
            error_location,
            launchable: false,
            still_running: Vec::new(),
            note: None,
        },
    ))
}
