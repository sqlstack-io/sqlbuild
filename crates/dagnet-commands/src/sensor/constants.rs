/// The command `sensor` answers.
pub(crate) const SENSOR_COMMAND: &str = "sensor";
/// Exit status of a misused command, as for other usage errors.
pub(crate) const SENSOR_USAGE_EXIT: i32 = 2;
/// Exit status when the function failed, timed out, or there was nothing to call it with.
pub(crate) const SENSOR_FAILED_EXIT: i32 = 1;
