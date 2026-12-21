use crate::declarations::models::TriggerDefinition;
use dagnet_control::scheduler::constants::MAX_TICKS_PER_BATCH;
use dagnet_control::scheduler::main::parse_cron::parse_cron;
use dagnet_control::scheduler::models::Schedule;
use dagnet_store::store::errors::ControlError;
use std::collections::BTreeMap;
pub fn validate_triggers(
    triggers: &BTreeMap<String, TriggerDefinition>,
    known: impl Fn(&str) -> bool,
) -> Result<(), ControlError> {
    for (name, trigger) in triggers {
        if name.trim().is_empty()
            || trigger.description.trim().is_empty()
            || !known(&trigger.job_key)
        {
            return Err(ControlError::Invalid(format!(
                "trigger {name} needs a description and a known job"
            )));
        }
        match &trigger.schedule {
            Schedule::Cron {
                expression,
                timezone,
            } => {
                parse_cron(expression, timezone)?;
            }
            Schedule::Calendar { times, .. } if times.len() > MAX_TICKS_PER_BATCH => {
                return Err(ControlError::Invalid(format!(
                    "calendar {name} exceeds {MAX_TICKS_PER_BATCH} upcoming times"
                )));
            }
            Schedule::Calendar { .. } => {}
        }
    }
    Ok(())
}
