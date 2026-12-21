//! A download's later batches, each authorized again in the read transaction that fetches it.

use crate::authorization::models::Action;
use crate::run_output::_helpers::reads::pages::text_after;
use crate::run_output::models::OutputDownload;
use dagnet_server::evidence::main::run_read::run_read;
use dagnet_store::store::errors::ControlError;

impl OutputDownload {
    /// The batch from `bound` on, authorized again where it is read; a run gone since ends it with an error.
    pub(crate) async fn batch_after(
        &self,
        bound: i64,
    ) -> Result<Option<(String, i64)>, ControlError> {
        let (location_id, target, run_id) = (self.run.0, self.run.1.as_str(), self.run.2);
        run_read(
            &self.store,
            (&self.reader.0, self.reader.1),
            (
                (location_id, target, run_id),
                self.default_role,
                Some(Action::ViewEvidence),
            ),
            async |transaction, _| text_after((transaction, &self.output), &self.view, bound).await,
        )
        .await?
        .ok_or_else(|| {
            ControlError::Invalid(format!(
                "run {run_id} was removed while its output downloaded"
            ))
        })
    }
}
