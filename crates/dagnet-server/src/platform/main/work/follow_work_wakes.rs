use crate::api::main::transport::work_woken::work_woken;
use crate::platform::{constants::WORK_WAKE_STREAM, types::FeedRead};
use dagnet_api::api::{
    errors::ClientError, main::client_refusal::client_refusal, models::ControlClient,
};
use uuid::Uuid;
/// Follows `target`'s change feed, calling `wake` each time the server says work was queued for this location or the feed may have missed it, until the feed ends or reaches its time limit. A change notice it cannot read wakes it too, since it may have been about work; keepalives never do.
pub async fn follow_work_wakes<N: serde::de::DeserializeOwned + Default>(
    connection: &ControlClient,
    location_id: Uuid,
    target: &str,
    wake: impl Fn(),
) -> Result<(), ClientError> {
    let endpoint = connection.endpoint(&[
        "api",
        "locations",
        &location_id.to_string(),
        "targets",
        target,
        "changes",
    ])?;
    let mut response = connection
        .client
        .get(endpoint)
        .timeout(WORK_WAKE_STREAM)
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        return Err(client_refusal(response).await);
    }
    let mut feed: FeedRead = Default::default();
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => return Ok(()),
            Err(error) if error.is_timeout() => return Ok(()),
            Err(error) => return Err(error.without_url().into()),
        };
        feed.0.extend_from_slice(&chunk);
        let (read, woken) = work_woken::<N>(feed);
        feed = read;
        if woken {
            wake();
        }
    }
}
