//! Source-specific readers retain authority; delivery owns only acknowledgements and skipping a platform event that can't be read.

use crate::webhooks::models::{WebhookEvent, WebhookSource};
use dagnet_auth::credentials::main::audit::read_audit_events::read_audit_events;
use dagnet_server::events::main::read_platform_events::read_platform_events;
use dagnet_server::events::models::UnreadableRow;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn read_events(
    transaction: ControlTransaction,
    source: WebhookSource,
    after: i64,
) -> Result<
    (
        ControlTransaction,
        Vec<Result<WebhookEvent, Box<UnreadableRow>>>,
    ),
    ControlError,
> {
    match source {
        WebhookSource::Platform => {
            let (transaction, events) =
                read_platform_events::<crate::platform::types::PlatformEvent>(transaction, after)
                    .await?;
            Ok((
                transaction,
                events
                    .into_iter()
                    .map(|event| event.map(WebhookEvent::Platform))
                    .collect(),
            ))
        }
        WebhookSource::SecurityAudit => {
            let (transaction, events) =
                read_audit_events(transaction, ((after, None), 100)).await?;
            Ok((
                transaction,
                events
                    .into_iter()
                    .map(Box::new)
                    .map(WebhookEvent::SecurityAudit)
                    .map(Ok)
                    .collect(),
            ))
        }
    }
}
