//! Log a summary of this server's control database writes each minute in which writers were contended.

use std::time::Duration;

use tokio::sync::watch;

use crate::health::_helpers::writer_summary::{contended_lines, writer_summary};
use crate::health::constants::WRITER_SUMMARY_SECONDS;
use dagnet_store::store::models::WriterActivity;

/// Until `stopped` turns true, each minute log every store's writer summary in which some writer waited a second or longer for its turn.
pub async fn writer_summaries(mut stopped: watch::Receiver<bool>) {
    let period = Duration::from_secs(WRITER_SUMMARY_SECONDS);
    let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    loop {
        tokio::select! {
            _ = ticks.tick() => {}
            _ = stopped.wait_for(|stopped| *stopped) => return,
        }
        for activity in WriterActivity::of_every_store() {
            let lines: Vec<String> = writer_summary(&activity)
                .map(|summary| contended_lines(&summary))
                .unwrap_or_default();
            for line in lines {
                eprintln!("{line}");
            }
        }
    }
}
