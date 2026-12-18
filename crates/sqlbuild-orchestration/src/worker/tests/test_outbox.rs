use std::sync::Arc;

use uuid::Uuid;

use crate::runs::models::{NodeOutcome, RunChange, RunChangeRequest};
use crate::worker::tests::helpers::finished;
use crate::worker::tests::test_types::OutboxAdmissionTestCase;
use crate::worker::types::RunOutbox;
use dagnet_worker::worker::errors::OutboxError;
use dagnet_worker::worker::models::OutboxShared;

#[test]
fn given_an_event_id_already_queued_when_queueing_again_then_one_content_per_id_is_sent() {
    let test_cases = [
        OutboxAdmissionTestCase {
            description: "the same content under the same ID is dropped as a retry",
            same_event_id: true,
            second: finished(NodeOutcome::Warn),
            expected_conflict: false,
            expected_queued: vec![finished(NodeOutcome::Warn)],
        },
        OutboxAdmissionTestCase {
            description: "other content under the same ID fails and keeps the first",
            same_event_id: true,
            second: finished(NodeOutcome::Success),
            expected_conflict: true,
            expected_queued: vec![finished(NodeOutcome::Warn)],
        },
        OutboxAdmissionTestCase {
            description: "other content under another ID is queued",
            same_event_id: false,
            second: finished(NodeOutcome::Success),
            expected_conflict: false,
            expected_queued: vec![finished(NodeOutcome::Warn), finished(NodeOutcome::Success)],
        },
    ];
    for test_case in test_cases {
        let outbox = RunOutbox {
            shared: Arc::new(OutboxShared::default()),
            sender: None,
        };
        let (run_id, first_id) = (Uuid::now_v7(), Uuid::now_v7());
        let request = |event_id: Uuid, change: RunChange| RunChangeRequest {
            event_id,
            run_id,
            claim_id: None,
            change,
        };
        outbox
            .push(request(first_id, finished(NodeOutcome::Warn)))
            .expect("first change");
        let second_id = [Uuid::now_v7(), first_id][usize::from(test_case.same_event_id)];

        let conflict = matches!(
            outbox.push(request(second_id, test_case.second.clone())),
            Err(OutboxError::ConflictingChange { event_id, position: 1, .. }) if event_id == first_id
        );

        let queued: Vec<RunChange> = outbox
            .shared
            .locked()
            .queued
            .iter()
            .map(|queued| queued.change.clone())
            .collect();
        assert_eq!(
            (conflict, queued),
            (test_case.expected_conflict, test_case.expected_queued),
            "{}",
            test_case.description
        );
    }
}
