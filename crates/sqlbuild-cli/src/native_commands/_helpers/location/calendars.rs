//! Evaluate only requests for the generation this location is serving.
use crate::native_commands::_helpers::location::execution::location_result;
use crate::native_commands::constants::SENSOR_RESULT_BYTES;
use crate::native_commands::models::LocationServe;
use dagnet_server::calendars::models::{CalendarAnswer, CalendarReply, CalendarRequest};
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::models::LocationWorkClient;
use std::path::Path;
use uuid::Uuid;

pub(crate) async fn renew_calendar(
    (options, script): (&LocationServe, &Path),
    (client, session): (&LocationWorkClient, Uuid),
    snapshot: Uuid,
) {
    let Ok(Some(request)) = client.poll_calendar(&options.target, session).await else {
        return;
    };
    if request.snapshot_id != snapshot {
        return;
    }
    let Ok(remaining) = (request.expires_at - chrono::Utc::now()).to_std() else {
        return;
    };
    let answer = match tokio::time::timeout(remaining, evaluate(options, script, &request)).await {
        Ok(Ok(answer)) => answer,
        _ => CalendarAnswer::CallbackFailed,
    };
    let _ = client
        .complete_calendar(&options.target, &CalendarReply { request, answer })
        .await;
}

async fn evaluate(
    options: &LocationServe,
    script: &Path,
    request: &CalendarRequest,
) -> Result<CalendarAnswer, ControlError> {
    let input = serde_json::json!({"renew_calendar":request})
        .to_string()
        .into_bytes();
    let (mut child, reply) = location_result((options, script), (input, SENSOR_RESULT_BYTES))?;
    let answer = reply.await?;
    if !child.wait().await?.success() {
        return Ok(CalendarAnswer::CallbackFailed);
    }
    Ok(answer)
}
