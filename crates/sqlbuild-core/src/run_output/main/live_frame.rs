//! The next frame of the live area: new rows printed once above the footer, then only the footer lines that changed, as one synchronized update.

use std::time::Instant;

use crate::run_output::constants::{
    ERASE_LINE_END, ERASE_SCREEN_END, FRAME_INTERVAL, SYNC_BEGIN, SYNC_END,
};
use crate::run_output::models::LiveArea;

/// The text that brings the terminal from `area` to `footer` with the pending rows above it, or `None` when it already shows them or a frame is not due.
#[must_use]
pub fn live_frame(
    area: &mut LiveArea,
    footer: &[String],
    (now, force): (Instant, bool),
) -> Option<String> {
    let due: bool = force
        || area
            .last_frame
            .is_none_or(|last| now.saturating_duration_since(last) >= FRAME_INTERVAL);
    if !due {
        return None;
    }
    let first_changed: usize = if area.pending.is_empty() {
        let unchanged: usize = area
            .drawn
            .iter()
            .zip(footer)
            .take_while(|(drawn, line)| drawn == line)
            .count();
        if unchanged == footer.len() && unchanged == area.drawn.len() {
            return None;
        }
        unchanged
    } else {
        0
    };
    let mut text: String = String::from(SYNC_BEGIN);
    match first_changed == area.drawn.len() && first_changed > 0 {
        true => text.push('\n'),
        false => text.push_str(&cursor_to_line(area.drawn.len(), first_changed)),
    }
    if !area.pending.is_empty() {
        text.push_str(ERASE_SCREEN_END);
        text.push_str(&std::mem::take(&mut area.pending));
    }
    let lines: Vec<String> = footer[first_changed.min(footer.len())..]
        .iter()
        .map(|line| format!("{line}{ERASE_LINE_END}"))
        .collect();
    text.push_str(&lines.join("\n"));
    if footer.len() < area.drawn.len() || footer.is_empty() {
        text.push_str(ERASE_SCREEN_END);
    }
    text.push_str(SYNC_END);
    area.drawn = footer.to_vec();
    area.last_frame = Some(now);
    Some(text)
}

/// The text that erases the footer and prints the pending rows, leaving the cursor at the start of a line for other output.
#[must_use]
pub fn clear_live_area(area: &mut LiveArea) -> String {
    if area.drawn.is_empty() && area.pending.is_empty() {
        return String::new();
    }
    let mut text: String = String::from(SYNC_BEGIN);
    text.push_str(&cursor_to_line(area.drawn.len(), 0));
    text.push_str(ERASE_SCREEN_END);
    text.push_str(&std::mem::take(&mut area.pending));
    text.push_str(SYNC_END);
    area.drawn.clear();
    text
}

/// Move from the end of the last of `drawn` footer lines to the start of footer line `line`.
fn cursor_to_line(drawn: usize, line: usize) -> String {
    if drawn == 0 {
        return String::new();
    }
    let up: usize = drawn.saturating_sub(1).saturating_sub(line);
    match up {
        0 => "\r".to_owned(),
        up => format!("\r\x1b[{up}A"),
    }
}
