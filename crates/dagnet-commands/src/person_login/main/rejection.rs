use dagnet_api::api::models::ApiErrorBody;
/// A conflict or permission refusal prints the server's own text, which says why and names the decision it was audited under.
pub async fn rejection(program: &str, response: reqwest::Response, action: &str) -> std::io::Error {
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return std::io::Error::other(format!(
            "CLI session is unavailable or revoked; run {program} login again"
        ));
    }
    match response.json::<ApiErrorBody>().await {
        Ok(body)
            if status == reqwest::StatusCode::CONFLICT
                || status == reqwest::StatusCode::FORBIDDEN =>
        {
            std::io::Error::other(format!("{action} refused: {}", body.error))
        }
        Ok(body) => std::io::Error::other(format!(
            "{action} rejected (HTTP {}{})",
            status.as_u16(),
            body.decision_id
                .map_or_else(String::new, |id| format!("; decision {id}"))
        )),
        Err(_) => std::io::Error::other(format!(
            "{action} rejected (HTTP {}); invalid error response",
            status.as_u16()
        )),
    }
}
