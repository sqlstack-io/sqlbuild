use crate::location::_helpers::answers::count_work_answer;
use crate::location::models::WorkRefusals;
use dagnet_api::api::errors::ClientError;
use dagnet_store::store::errors::ControlError;
/// Ask the server for work: the claim it gave, if any, and `refusals` after its answer.
pub async fn poll_work<T>(
    poll: impl std::future::Future<Output = Result<Option<T>, ClientError>>,
    refusals: WorkRefusals,
) -> Result<(Option<T>, WorkRefusals), ControlError> {
    let answer = poll.await;
    let refusals = count_work_answer(&answer, refusals)?;
    Ok((answer.unwrap_or_default(), refusals))
}
