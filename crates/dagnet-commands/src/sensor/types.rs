use crate::sensor::models::{SensorTrialArguments, TrialEvents};

pub(crate) type ReadEvents<E> =
    fn(&SensorTrialArguments) -> Result<(uuid::Uuid, TrialEvents<E>), String>;
