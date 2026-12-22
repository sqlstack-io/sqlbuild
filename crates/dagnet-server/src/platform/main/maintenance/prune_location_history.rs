use crate::platform::constants::{LOCATION_INSTANCES, LOCATION_WORK, SENSOR_EVALUATIONS};
use crate::platform::constants::{LOCATION_RETENTION_DAYS, SENSOR_EVALUATION_RETENTION_DAYS};
use crate::platform::main::maintenance::drain::drain;
use chrono::TimeDelta;
use dagnet_store::store::{
    errors::ControlError,
    models::{ControlStore, Parameter},
};
/// Remove expired work before unused sessions and keep each sensor’s newest attempt.
pub async fn prune_location_history(store: &ControlStore) -> Result<(), ControlError> {
    for sql in [LOCATION_WORK, LOCATION_INSTANCES] {
        drain(store, sql, |now| {
            vec![Parameter::Time(
                now - TimeDelta::days(LOCATION_RETENTION_DAYS),
            )]
        })
        .await?;
    }
    drain(store, SENSOR_EVALUATIONS, |now| {
        vec![Parameter::Time(
            now - TimeDelta::days(SENSOR_EVALUATION_RETENTION_DAYS),
        )]
    })
    .await
}
