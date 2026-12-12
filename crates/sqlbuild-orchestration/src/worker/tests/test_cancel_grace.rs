use std::time::Duration;

use crate::worker::constants::{CONTROL_STOP_MARGIN, WORKER_SILENCE_LIMIT};
use crate::worker::main::cancel_grace::{kill_due, lost_control_grace, parse_max_cancel_grace};

const fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn without_stopping_steps_the_worker_is_killed_after_sixty_seconds() {
    let cap = secs(600);
    assert!(!kill_due(secs(59), Duration::ZERO, cap));
    assert!(kill_due(secs(60), Duration::ZERO, cap));
}

#[test]
fn a_long_grace_is_honoured_past_sixty_seconds() {
    let cap = secs(600);
    assert!(!kill_due(secs(61), secs(119), cap));
    assert!(!kill_due(secs(179), secs(1), cap));
    assert!(kill_due(secs(180), Duration::ZERO, cap));
}

#[test]
fn the_cap_kills_even_when_a_step_reports_more_grace() {
    let cap = secs(600);
    assert!(!kill_due(secs(599), secs(3_000), cap));
    assert!(kill_due(secs(600), secs(3_000), cap));
}

#[test]
fn max_cancel_grace_takes_durations_of_at_least_a_minute() {
    assert_eq!(parse_max_cancel_grace("10m").ok(), Some(secs(600)));
    assert_eq!(parse_max_cancel_grace("1m").ok(), Some(secs(60)));
    assert!(parse_max_cancel_grace("30s").is_err());
    assert!(parse_max_cancel_grace("1 month").is_err());
    assert!(parse_max_cancel_grace("soon").is_err());
}

#[test]
fn a_lost_worker_stops_its_steps_before_the_server_releases_its_claims() {
    for silent in [secs(10), secs(300), secs(470)] {
        let grace = lost_control_grace(silent);
        assert!(
            silent + grace + CONTROL_STOP_MARGIN <= WORKER_SILENCE_LIMIT,
            "silent {silent:?} grace {grace:?}"
        );
    }
    assert_eq!(lost_control_grace(secs(300)), secs(180));
    assert_eq!(lost_control_grace(secs(480)), secs(5));
    assert_eq!(lost_control_grace(secs(900)), secs(5));
}
