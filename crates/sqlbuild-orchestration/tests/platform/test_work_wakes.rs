use crate::platform::tests::test_types::WorkWakeTestCase;
use dagnet_server::api::main::transport::work_woken::work_woken;
use dagnet_server::platform::types::FeedRead;

#[test]
fn given_a_location_change_feed_when_frames_arrive_then_only_work_notices_wake_its_plan_slots() {
    let test_cases = [
        WorkWakeTestCase {
            description: "a keepalive never wakes",
            chunks: &[b"event: keepalive\ndata: {}\n\n"],
            expected_wakes: &[false],
        },
        WorkWakeTestCase {
            description: "queued work wakes",
            chunks: &[b"event: changed\ndata: {\"topic\":\"location_work\"}\n\n"],
            expected_wakes: &[true],
        },
        WorkWakeTestCase {
            description: "a feed that may have missed changes wakes",
            chunks: &[b"event: changed\ndata: {\"topic\":\"all\"}\n\n"],
            expected_wakes: &[true],
        },
        WorkWakeTestCase {
            description: "another topic does not wake",
            chunks: &[b"event: changed\ndata: {\"topic\":\"runs\"}\n\n"],
            expected_wakes: &[false],
        },
        WorkWakeTestCase {
            description: "a change notice it cannot read wakes",
            chunks: &[b"event: changed\ndata: {\"topic\n\n"],
            expected_wakes: &[true],
        },
        WorkWakeTestCase {
            description: "a frame split across chunks wakes once it ends",
            chunks: &[
                b"event: chan",
                b"ged\ndata: {\"topic\":\"loca",
                b"tion_work\"}\n",
                b"\n",
            ],
            expected_wakes: &[false, false, false, true],
        },
        WorkWakeTestCase {
            description: "fields without a space and CRLF line endings",
            chunks: &[b"event:changed\r\ndata:{\"topic\":\"location_work\"}\r\n\r\n"],
            expected_wakes: &[true],
        },
        WorkWakeTestCase {
            description: "a keepalive after queued work in one chunk still wakes",
            chunks: &[
                b"event: changed\ndata: {\"topic\":\"location_work\"}\n\nevent: keepalive\ndata: {}\n\n",
            ],
            expected_wakes: &[true],
        },
    ];
    for test_case in test_cases {
        let mut feed: FeedRead = Default::default();
        let mut wakes: Vec<bool> = Vec::new();
        for chunk in test_case.chunks {
            feed.0.extend_from_slice(chunk);
            let (read, woken) = work_woken::<crate::node_states::models::NodeState>(feed);
            feed = read;
            wakes.push(woken);
        }
        assert_eq!(wakes, test_case.expected_wakes, "{}", test_case.description);
    }
}
