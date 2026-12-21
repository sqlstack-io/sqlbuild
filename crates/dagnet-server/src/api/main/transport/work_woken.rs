use crate::api::models::ChangeNotice;
use crate::platform::constants::WORK_WAKE_TOPICS;
use crate::platform::types::FeedRead;
/// Reads each whole line of a change feed's unread bytes into the frame under way (its event and data), giving back what is left of all three and whether a frame it finished should wake the location: a change notice naming work queued for it or a feed that may have missed some, or a change notice it cannot read.
pub fn work_woken<N: serde::de::DeserializeOwned + Default>(
    (mut pending, mut event, mut data): FeedRead,
) -> (FeedRead, bool) {
    let mut woken = false;
    while let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
        let line: Vec<u8> = pending.drain(..=end).collect();
        let line: &[u8] = line.trim_ascii_end();
        if let Some(field) = line.strip_prefix(b"event:") {
            event = field.trim_ascii().to_vec();
        } else if let Some(field) = line.strip_prefix(b"data:") {
            data.extend_from_slice(field);
        } else if line.is_empty() {
            woken |= event == b"changed"
                && match serde_json::from_slice::<ChangeNotice<N>>(&data) {
                    Ok(notice) => WORK_WAKE_TOPICS.contains(&notice.topic.as_str()),
                    Err(_) => true,
                };
            event.clear();
            data.clear();
        }
    }
    ((pending, event, data), woken)
}
