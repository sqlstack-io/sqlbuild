use crate::native_commands::_helpers::command::runtime::scheduler_runtime;
use crate::native_commands::tests::test_types::SchedulerStackTestCase;

/// The scheduler runtime's workers hold more stack than the 2 MiB a default worker gets.
#[test]
fn given_the_scheduler_runtime_when_a_task_fills_a_large_stack_frame_then_it_finishes() {
    let test_cases = [SchedulerStackTestCase {
        description: "a task that writes 3 MiB of stack, which overflows a default worker",
        expected_written: 3 << 20,
    }];

    for test_case in test_cases {
        let runtime = scheduler_runtime().expect("scheduler runtime");
        let written = runtime.block_on(async {
            tokio::spawn(async {
                let mut frame = [0_u8; 3 << 20];
                frame.fill(7);
                std::hint::black_box(&frame)
                    .iter()
                    .filter(|byte| **byte == 7)
                    .count()
            })
            .await
            .expect("task on a scheduler worker")
        });
        assert_eq!(
            written, test_case.expected_written,
            "{}",
            test_case.description
        );
    }
}
