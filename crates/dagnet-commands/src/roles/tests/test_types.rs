/// A task run on the scheduler runtime and the bytes of stack it should write.
pub(super) struct SchedulerStackTestCase {
    pub(super) description: &'static str,
    pub(super) expected_written: usize,
}
