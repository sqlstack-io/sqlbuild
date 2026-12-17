//! Model-level cursor safety policy overrides over project configuration.

use crate::planner_resolution::_helpers::cursor::cursor_safety::{safety_duration, safety_error};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyString;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::records::main::construct::enum_from_value::enum_from_value;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::model_config::main::config::config_value::config_value;
use sqlbuild_python_front::model_config::main::config::model_values::model_values;

const POLICY_DISABLED: &str = "disabled";
/// The policy field holding how far past the cap a capped bound is only noted.
const WARN_AFTER: &str = "warn_after";

/// The policy class, its distance field, and the model keys overriding distance and action.
struct PolicyFields {
    class: RecordId,
    distance: &'static str,
    distance_key: &'static str,
    action_key: &'static str,
    warn_key: &'static str,
    /// Whether this is the future-end policy, for its safety error.
    future: bool,
}

const FUTURE_POLICY: PolicyFields = PolicyFields {
    class: RecordId::FutureCursorsConfig,
    distance: "max_distance",
    distance_key: "cursor_future_max_distance",
    action_key: "cursor_future_action",
    warn_key: "cursor_future_warn_after",
    future: true,
};

const START_POLICY: PolicyFields = PolicyFields {
    class: RecordId::StartCursorsConfig,
    distance: "max_ahead",
    distance_key: "cursor_start_max_ahead",
    action_key: "cursor_start_max_action",
    warn_key: "cursor_start_warn_after",
    future: false,
};

fn resolve_policy<'py>(
    model: &Bound<'py, PyAny>,
    project_config: &Bound<'py, PyAny>,
    fields: &PolicyFields,
) -> PyResult<Bound<'py, PyAny>> {
    let py = model.py();
    let class = record_class(py, fields.class)?;
    let configured = if project_config.is_truthy()? {
        project_config.clone()
    } else {
        class.call0()?
    };
    let values = model_values(model)?;
    let raw_distance = config_value(py, &values, fields.distance_key)?;
    let raw_action = config_value(py, &values, fields.action_key)?;
    let raw_warn = config_value(py, &values, fields.warn_key)?;
    let mut distance = configured.getattr(fields.distance)?;
    if raw_distance.is_instance_of::<PyString>() {
        distance = if raw_distance.eq(POLICY_DISABLED)? {
            py.None().into_bound(py)
        } else {
            raw_distance
        };
    }
    let mut action = native_field(&configured, "action")?;
    if raw_action.is_instance_of::<PyString>() {
        action = enum_from_value(py, RecordId::FutureCursorAction, raw_action)?;
    }
    let mut warn_after = native_field(&configured, WARN_AFTER)?;
    if raw_warn.is_instance_of::<PyString>() {
        warn_after = raw_warn;
    }
    if distance.is_none() {
        return Ok(py.None().into_bound(py));
    }
    call_with(
        &class,
        &[
            (fields.distance, distance),
            ("action", action),
            (WARN_AFTER, warn_after),
        ],
    )
}

/// Refuses a model's capping policies whose `warn_after` is shorter than their cap distance, which would note no cap.
pub(crate) fn refuse_short_warn_after(
    future_config: &Bound<'_, PyAny>,
    start_config: &Bound<'_, PyAny>,
) -> PyResult<()> {
    for (policy, fields) in [
        (future_config, &FUTURE_POLICY),
        (start_config, &START_POLICY),
    ] {
        if policy.is_none() {
            continue;
        }
        let distance = native_field(policy, fields.distance)?;
        let warn_after = native_field(policy, WARN_AFTER)?;
        if native_field(policy, "action")?.eq("cap")?
            && !warn_after.is_none()
            && below(&warn_after, &distance, fields.future)?
        {
            return Err(safety_error(
                policy.py(),
                if fields.future {
                    ErrorId::FutureCursorSafety
                } else {
                    ErrorId::MaximumAutomaticStart
                },
                &format!(
                    "{} '{}' must be at least {} '{}'",
                    fields.warn_key,
                    warn_after.str()?,
                    fields.distance_key,
                    distance.str()?
                ),
            ));
        }
    }
    Ok(())
}

/// Whether `warn_after` is a shorter span than the cap `distance`, a month counted as 30 days.
fn below(
    warn_after: &Bound<'_, PyAny>,
    distance: &Bound<'_, PyAny>,
    future: bool,
) -> PyResult<bool> {
    let seconds = |value: &Bound<'_, PyAny>| -> PyResult<i64> {
        let span = safety_duration(value, future)?;
        Ok(
            (((span.months * 30 + span.days) * 24 + span.hours) * 60 + span.minutes) * 60
                + span.seconds,
        )
    };
    Ok(seconds(warn_after)? < seconds(distance)?)
}

/// The future-end policy for one model, model configuration taking precedence.
pub(crate) fn future_cursor_config<'py>(
    model: &Bound<'py, PyAny>,
    project_config: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    resolve_policy(model, project_config, &FUTURE_POLICY)
}

/// The automatic-start policy for one model, model configuration taking precedence.
pub(crate) fn start_cursor_config<'py>(
    model: &Bound<'py, PyAny>,
    project_config: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    resolve_policy(model, project_config, &START_POLICY)
}
