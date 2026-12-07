//! Why a sensor's settings can't be published.

use crate::sensors::constants::MAX_SENSOR_TIMEOUT_SECONDS;
use crate::sensors::models::SensorDefinition;

/// The refusal of `sensor`'s settings: a timeout longer than `MAX_SENSOR_TIMEOUT_SECONDS`, or `on_resume` on a polling sensor, which has no events to catch up on or skip.
#[must_use]
pub fn sensor_setting_error(name: &str, sensor: &SensorDefinition) -> Option<String> {
    let timeout = sensor.timeout_seconds.get();
    if timeout > MAX_SENSOR_TIMEOUT_SECONDS {
        return Some(format!(
            "sensor {name}: timeout_seconds is {timeout}; the most is {MAX_SENSOR_TIMEOUT_SECONDS}, because a running sensor holds its location's other sensors, plans and sync until it returns"
        ));
    }
    (sensor.when.is_none() && sensor.on_resume.is_some()).then(|| {
        format!(
            "sensor {name}: on_resume needs a when condition; a polling sensor has no events from while it was paused to catch up on or skip, so remove on_resume"
        )
    })
}
