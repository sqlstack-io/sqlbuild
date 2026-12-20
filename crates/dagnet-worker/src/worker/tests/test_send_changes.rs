use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dagnet_api::api::errors::ClientError;
use uuid::Uuid;

use crate::worker::main::send_changes::send_changes;
use crate::worker::models::{Grace, Outbox, OutboxShared};
use crate::worker::tests::test_types::{Note, SendChangesTestCase};

#[test]
fn given_the_servers_first_answer_when_draining_then_the_batch_is_retried_or_sending_stops_with_why()
 {
    let test_cases = [
        SendChangesTestCase {
            description: "a busy server is retried and the same batch is then acknowledged",
            first_answer: Some(503),
            expected_posts: 2,
            expected_failure: None,
            expected_refusal: false,
        },
        SendChangesTestCase {
            description: "a claim the server ended stops sending and is no refusal the server would still take",
            first_answer: Some(410),
            expected_posts: 1,
            expected_failure: Some("has already ended this run or given it to another worker"),
            expected_refusal: false,
        },
        SendChangesTestCase {
            description: "an older server stops sending and still answers the run's single reports",
            first_answer: Some(404),
            expected_posts: 1,
            expected_failure: Some("older than this worker"),
            expected_refusal: true,
        },
        SendChangesTestCase {
            description: "an answering server acknowledges the batch at once",
            first_answer: None,
            expected_posts: 1,
            expected_failure: None,
            expected_refusal: false,
        },
    ];
    for test_case in test_cases {
        let posts: Arc<Mutex<Vec<Vec<Note>>>> = Arc::default();
        let posted = Arc::clone(&posts);
        let first_answer = test_case.first_answer;
        let outbox = Outbox::open(|sending: Arc<OutboxShared<Note>>| {
            Ok::<_, std::convert::Infallible>(std::thread::spawn(move || {
                let lost = AtomicBool::new(false);
                let grace = Grace {
                    period: Duration::from_secs(10),
                    variable: "TEST_GRACE",
                };
                send_changes(
                    &sending,
                    |batch| {
                        let mut posted = posted.lock().expect("posts");
                        posted.push(batch.to_vec());
                        first_answer
                            .filter(|_| posted.len() == 1)
                            .map(|status| {
                                ClientError::Rejected(
                                    reqwest::StatusCode::from_u16(status).expect("status"),
                                )
                            })
                            .map_or(Ok(()), Err)
                    },
                    (grace, &lost),
                );
            }))
        })
        .expect("sender");
        let notes = [
            Note {
                id: Uuid::now_v7(),
                text: "first",
            },
            Note {
                id: Uuid::now_v7(),
                text: "second",
            },
        ];

        for note in &notes {
            outbox
                .push(note.clone())
                .expect("queue before sending stops");
        }
        let drained = outbox.drain();
        let refusal = outbox.refusal();
        outbox.close();

        let failure: Option<String> = drained.as_ref().err().map(ToString::to_string);
        let posts = posts.lock().expect("posts").clone();
        assert_eq!(
            (
                posts.len(),
                posts.iter().all(|batch| batch == &notes),
                drained.is_ok(),
                failure.as_deref().is_some_and(|failure| test_case
                    .expected_failure
                    .is_some_and(|expected| failure.contains(expected))),
                refusal.is_some_and(|refusal| Some(refusal) == failure),
            ),
            (
                test_case.expected_posts,
                true,
                test_case.expected_failure.is_none(),
                test_case.expected_failure.is_some(),
                test_case.expected_refusal,
            ),
            "{}: {drained:?}",
            test_case.description
        );
    }
}
