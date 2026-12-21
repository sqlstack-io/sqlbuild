//! A download's later batches, each authorized again in the read transaction that fetches it.

use crate::evidence::main::run_read::run_read;
use crate::run_output::_helpers::reads::pages::text_after;
use crate::run_output::models::OutputDownload;
use crate::run_output::types::OutputAccess;
use dagnet_store::store::errors::ControlError;

impl OutputDownload {
    /// The batch from `bound` on, authorized again where it is read; a run gone since ends it with an error.
    pub(crate) async fn batch_after<A: OutputAccess>(
        &self,
        bound: i64,
    ) -> Result<Option<(String, i64)>, ControlError>
    where
        crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
    {
        let (location_id, target, run_id) = (self.run.0, self.run.1.as_str(), self.run.2);
        run_read(
            &self.store,
            (&self.reader.0, self.reader.1),
            (
                (location_id, target, run_id),
                self.default_role,
                Some(A::view_evidence()),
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
