//! Maximum automatic-start recovery and evidence boundary.

use crate::planner_resolution::_helpers::cursor::cursor_bounds::apply_typed_cursor_replay_policy;
use crate::planner_resolution::_helpers::cursor::cursor_bounds::optional_scalar;
use crate::planner_resolution::_helpers::cursor::cursor_bounds::required_scalar;
use crate::planner_resolution::_helpers::cursor::cursor_bounds::scalars;
use crate::planner_resolution::_helpers::cursor::cursor_safety::horizon;
use crate::planner_resolution::_helpers::cursor::cursor_safety::replace;
use crate::planner_resolution::_helpers::cursor::cursor_safety::safety_duration;
use crate::planner_resolution::_helpers::cursor::cursor_safety::safety_error;
use crate::planner_resolution::_helpers::cursor::cursor_safety::safety_grain;
use crate::planner_resolution::_helpers::cursor::cursor_safety::timestamp_bound;
use crate::planner_resolution::_helpers::cursor::cursor_safety::utc_clock;
use crate::planner_resolution::_helpers::references::values::string;
use crate::planner_resolution::types::ReplayValues;
use pyo3::IntoPyObject;
use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyErr;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use sqlbuild_cursor::algebra::main::compare::compare;
use sqlbuild_cursor::algebra::main::floor_to_grain::floor_to_grain;
use sqlbuild_cursor::planner::main::eligible_start::eligible_start;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::cursor::main::scalars::render_value::render_value;
use sqlbuild_python_front::cursor::models::CursorSession;
use sqlbuild_python_project::planner_phases::main::object::object;
use std::cmp::Ordering;

const APPLY_MAXIMUM_START_POLICY_OPTIONS: (&[&str], &[&str]) = (
    &[
        "bounds",
        "snapshot",
        "cursor_type",
        "cursor_grain",
        "cursor_start",
        "lookback",
        "backfill_duration",
        "policy",
        "has_start_override",
    ],
    &[],
);

/// Caps a start past the horizon, or refuses it; only an applied cap within `warn_after` is a note, every refusal warns.
#[python_entry("apply_maximum_start_policy", keywords = APPLY_MAXIMUM_START_POLICY_OPTIONS)]
pub(crate) fn apply_maximum_start_policy<'py>(
    (bounds, snapshot, policy): (Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>),
    (cursor_start, cursor_grain): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (cursor_type, lookback, backfill_duration): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    has_start_override: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = bounds.py();
    let replay: ReplayValues<'_, 'py> = (cursor_type, lookback, backfill_duration);
    let physical = native_field(&snapshot, "physical_target_max")?;
    let physical = if physical.is_truthy()? {
        physical
    } else {
        native_field(&snapshot, "target_max")?
    };
    let config = native_field(&policy, "config")?;
    let clock = native_field(&policy, "invocation_time")?;
    if config.is_none()
        || native_field(&config, "max_ahead")?.is_none()
        || !replay.0.eq("timestamp")?
        || clock.is_none()
        || has_start_override
        || physical.is_none()
    {
        return Ok(bounds);
    }
    if !timestamp_bound(&native_field(&bounds, "start")?)?
        || !timestamp_bound(&native_field(&bounds, "end")?)?
    {
        return Ok(bounds);
    }
    let duration = safety_duration(&native_field(&config, "max_ahead")?, false)?;
    if !timestamp_bound(&physical)? {
        return Err(safety_error(
            py,
            ErrorId::MaximumAutomaticStart,
            "automatic start requires a timestamp cursor",
        ));
    }
    let session = CursorSession::new(py)?;
    let grain = cursor_grain.clone();
    let horizon = horizon(&session, &physical, (&clock, &grain), &duration)?;
    let bucket = floor_to_grain(
        &session.scalar(&physical)?,
        Some(safety_grain(&session, &grain)?),
    );
    if session.checked(compare(&bucket, &horizon, &session))? != Ordering::Greater {
        return Ok(bounds);
    }
    let target = optional_scalar(&session, &native_field(&snapshot, "target_eligible_max")?)?;
    let upstream = if target.is_none() {
        scalars(&session, &snapshot, "upstream_mins")?
    } else {
        Vec::new()
    };
    let mut eligible = session.checked(eligible_start(
        target.as_ref(),
        &upstream,
        &horizon,
        &session,
    ))?;
    if eligible.is_none() && !cursor_start.is_none() {
        let cursor_start = if timestamp_bound(cursor_start)? {
            session.scalar(cursor_start)?
        } else {
            required_scalar(&session, cursor_start, &string(py, "timestamp"))?
        };
        if session.checked(compare(&cursor_start, &horizon, &session))? != Ordering::Greater {
            eligible = Some(cursor_start);
        }
    }
    let effective = if let Some(eligible) = &eligible {
        apply_typed_cursor_replay_policy(
            (
                &session.python_scalar(eligible)?,
                &native_field(&bounds, "end")?,
            ),
            (cursor_start, replay),
            false,
        )?
    } else {
        native_field(&bounds, "start")?
    };
    let warn_after = native_field(&config, "warn_after")?;
    let relation = native_field(&snapshot, "target_relation")?;
    let column = native_field(&snapshot, "destination_cursor_column")?;
    let evidence = new_record_with(
        py,
        RecordId::MaximumStartSafetyEvidence,
        &[
            ("action", native_field(&config, "action")?),
            ("max_ahead", native_field(&config, "max_ahead")?),
            (
                "invocation_time",
                call_with(
                    &record_class(py, RecordId::TimestampValue)?,
                    &[("value", utc_clock(&clock)?)],
                )?,
            ),
            ("physical_target_max", physical.clone()),
            (
                "highest_eligible_target_max",
                native_field(&snapshot, "target_eligible_max")?,
            ),
            ("effective_start", effective.clone()),
            ("maximum_allowed_start", session.python_scalar(&horizon)?),
            (
                "target_relation",
                if relation.is_truthy()? {
                    relation
                } else {
                    string(py, "")
                },
            ),
            (
                "cursor_column",
                if column.is_truthy()? {
                    column
                } else {
                    string(py, "")
                },
            ),
            ("warn_after", warn_after.clone()),
            ("warns", true.into_pyobject(py)?.to_owned().into_any()),
        ],
    )?;
    let error = |non_idempotent: bool| -> PyResult<Bound<'py, PyAny>> {
        Err(PyErr::from_value(call_with(
            &error_class(py, ErrorId::MaximumAutomaticStart)?,
            &[
                (
                    "message",
                    string(py, &exceeded_message(&evidence, non_idempotent)?),
                ),
                ("evidence", evidence.clone()),
            ],
        )?))
    };
    if native_field(&config, "action")?.eq("error")?
        || eligible.is_none()
        || session.checked(compare(&session.scalar(&effective)?, &horizon, &session))?
            == Ordering::Greater
    {
        return error(false);
    }
    let strategy = native_field(&policy, "incremental_strategy")?;
    if !strategy.eq("delete_insert")? && !strategy.eq("merge")? {
        return error(true);
    }
    let within_warn_after = !warn_after.is_none() && {
        let warn_horizon = crate::planner_resolution::_helpers::cursor::cursor_safety::horizon(
            &session,
            &physical,
            (&clock, &grain),
            &safety_duration(&warn_after, false)?,
        )?;
        session.checked(compare(&bucket, &warn_horizon, &session))? != Ordering::Greater
    };
    let evidence = if within_warn_after {
        replace(
            &evidence,
            &[("warns", false.into_pyobject(py)?.to_owned().into_any())],
        )?
    } else {
        evidence
    };
    replace(
        &bounds,
        &[("start", effective), ("maximum_start_safety", evidence)],
    )
}

fn rendered(value: &Bound<'_, PyAny>) -> PyResult<String> {
    object(value.py(), render_value(value)?)?.extract()
}

/// The message of an automatic start that exceeds its horizon.
fn exceeded_message(evidence: &Bound<'_, PyAny>, non_idempotent: bool) -> PyResult<String> {
    let detail: &str = if non_idempotent {
        " on a non-idempotent materialization"
    } else {
        ""
    };
    let highest = native_field(evidence, "highest_eligible_target_max")?;
    let highest: String = if highest.is_none() {
        "None".to_owned()
    } else {
        string(evidence.py(), &rendered(&highest)?)
            .repr()?
            .to_string()
    };
    Ok(format!(
        "maximum automatic start policy exceeded{detail}: physical target MAX='{}', highest eligible MAX={highest}, effective post-lookback start='{}', horizon='{}', action={}, input={}.{}",
        rendered(&native_field(evidence, "physical_target_max")?)?,
        rendered(&native_field(evidence, "effective_start")?)?,
        rendered(&native_field(evidence, "maximum_allowed_start")?)?,
        native_field(&native_field(evidence, "action")?, "value")?.str()?,
        native_field(evidence, "target_relation")?.str()?,
        native_field(evidence, "cursor_column")?.str()?,
    ))
}
