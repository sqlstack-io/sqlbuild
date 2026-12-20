//! Log a summary of this server's control database writes each minute in which writers were contended.

use std::time::Duration;

use tokio::sync::watch;

use crate::store::models::WriterActivity;
use crate::writer_summary::_helpers::contended_lines::contended_lines;
use crate::writer_summary::constants::WRITER_SUMMARY_SECONDS;
use crate::writer_summary::main::writer_summary::writer_summary;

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
