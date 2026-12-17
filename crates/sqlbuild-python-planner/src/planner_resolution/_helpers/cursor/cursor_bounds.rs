//! Snapshot conversion and cursor window policy boundary.

use sqlbuild_host::entries::models::ExecutorHost;

use crate::planner_resolution::_helpers::references::values::string;
use crate::planner_resolution::_helpers::safety::maximum_safety::apply_maximum_start_policy;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_cursor::algebra::models::{DurationSpan, Scalar};
use sqlbuild_cursor::planner::main::exclusive_end_override::exclusive_end_override;
use sqlbuild_cursor::planner::main::raw_bounds::raw_bounds;
use sqlbuild_cursor::planner::main::replay_start::replay_start;
use sqlbuild_cursor::planner::models::{CursorKind, CursorSnapshot, ReplayPolicy};
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::cursor::main::conversion::algebra_error::algebra_error;
use sqlbuild_python_front::cursor::main::scalars::try_parse::try_parse;
use sqlbuild_python_front::cursor::models::CursorSession;

pub(crate) fn optional_scalar<'py>(
    session: &CursorSession<'py>,
    value: &Bound<'py, PyAny>,
) -> PyResult<Option<Scalar>> {
    if value.is_none() {
        Ok(None)
    } else {
        session.scalar(value).map(Some)
    }
}

pub(crate) fn scalars<'py>(
    session: &CursorSession<'py>,
    object: &Bound<'py, PyAny>,
    field: &str,
) -> PyResult<Vec<Scalar>> {
    object
        .getattr(field)?
        .try_iter()?
        .map(|value| session.scalar(&value?))
        .collect()
}

fn read_snapshot<'py>(
    session: &CursorSession<'py>,
    object: &Bound<'py, PyAny>,
) -> PyResult<CursorSnapshot> {
    let mut end_inputs: Vec<(Option<Scalar>, Option<Scalar>)> = Vec::new();
    for pair in native_field(object, "upstream_end_inputs")?.try_iter()? {
        let pair = pair?;
        end_inputs.push((
            optional_scalar(session, &pair.get_item(0)?)?,
            optional_scalar(session, &pair.get_item(1)?)?,
        ));
    }
    Ok(CursorSnapshot {
        target_max: optional_scalar(session, &native_field(object, "target_max")?)?,
        upstream_mins: scalars(session, object, "upstream_mins")?,
        upstream_maxes: scalars(session, object, "upstream_maxes")?,
        terminal_starts: scalars(session, object, "upstream_terminal_starts")?,
        terminal_ends: scalars(session, object, "upstream_terminal_ends")?,
        availability_ends: scalars(session, object, "upstream_availability_ends")?,
        any_input: native_field(object, "cursor_watermark_mode")?.eq("any")?,
        end_inputs,
    })
}

pub(crate) fn duration(value: &Bound<'_, PyAny>) -> PyResult<Option<DurationSpan>> {
    if value.is_none() {
        return Ok(None);
    }
    let class = record_class(value.py(), RecordId::Duration)?;
    let parsed = if value.is_instance(&class)? {
        value.clone()
    } else {
        class.call_method1("parse", (value,))?
    };
    if parsed.is_none() {
        return Ok(None);
    }
    let field = |name: &str| -> PyResult<i64> { native_field(&parsed, name)?.extract() };
    Ok(Some(DurationSpan {
        months: field("years")? * 12 + field("months")?,
        days: field("days")?,
        hours: field("hours")?,
        minutes: field("minutes")?,
        seconds: field("seconds")?,
    }))
}

fn read_policy<'py>(
    session: &CursorSession<'py>,
    replay: &ReplayInputs<'py>,
    has_start_override: bool,
) -> PyResult<ReplayPolicy> {
    let floor = replay.cursor_start.clone();
    let cursor_type = replay.cursor_type.clone();
    let floor =
        if floor.is_none() || !(cursor_type.eq("timestamp")? || cursor_type.eq("integer")?) {
            None
        } else if session.scalar_typed(&floor)? {
            Some(session.scalar(&floor)?)
        } else {
            try_parse(&floor, &cursor_type)?
                .map(|value| session.scalar(&value))
                .transpose()?
        };
    Ok(ReplayPolicy {
        floor,
        lookback: duration(&replay.lookback)?,
        backfill: duration(&replay.backfill_duration)?,
        has_backfill: !replay.backfill_duration.is_none(),
        has_start_override,
    })
}

/// The cursor settings the replay policy reads.
pub(crate) struct ReplayInputs<'py> {
    pub(crate) cursor_start: Bound<'py, PyAny>,
    pub(crate) cursor_type: Bound<'py, PyAny>,
    pub(crate) lookback: Bound<'py, PyAny>,
    pub(crate) backfill_duration: Bound<'py, PyAny>,
}

impl<'py> ReplayInputs<'py> {
    /// The replay settings named by keyword `args`.
    pub(crate) fn read(args: &KeywordArguments<'py>) -> PyResult<Self> {
        Ok(Self {
            cursor_start: args.value("cursor_start")?,
            cursor_type: args.value("cursor_type")?,
            lookback: args.value("lookback")?,
            backfill_duration: args.value("backfill_duration")?,
        })
    }
}

#[pyfunction]
#[pyo3(name = "apply_typed_cursor_replay_policy", signature = (**kwargs))]
pub(crate) fn apply_typed_cursor_replay_policy_keywords<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "apply_typed_cursor_replay_policy",
        kwargs,
        (
            &[
                "start",
                "end",
                "cursor_start",
                "cursor_type",
                "lookback",
                "backfill_duration",
                "has_start_override",
            ],
            &[],
        ),
    )?;
    apply_typed_cursor_replay_policy(
        (&args.value("start")?, &args.value("end")?),
        &ReplayInputs::read(&args)?,
        args.flag("has_start_override")?,
    )
}

/// The start of `start`..`end` after `replay`'s lookback, backfill and floor.
pub(crate) fn apply_typed_cursor_replay_policy<'py>(
    (start, end): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    replay: &ReplayInputs<'py>,
    has_start_override: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = start.py();
    let session = CursorSession::new(py)?;
    let cursor_type: Option<String> = replay.cursor_type.extract()?;
    let start = session.scalar(start)?;
    let end = session.scalar(end)?;
    let policy = read_policy(&session, replay, has_start_override)?;
    let result = session.checked(replay_start(
        (&start, &end),
        &policy,
        &CursorKind {
            cursor_type: cursor_type.as_deref(),
            grain: None,
        },
        &session,
    ))?;
    session.python_scalar(&result)
}

pub(crate) fn required_scalar<'py>(
    session: &CursorSession<'py>,
    raw: &Bound<'py, PyAny>,
    cursor_type: &Bound<'py, PyAny>,
) -> PyResult<Scalar> {
    let Some(value) = try_parse(raw, cursor_type)? else {
        return Err(algebra_error(
            raw.py(),
            &format!("invalid cursor value: {}", raw.str()?),
        ));
    };
    session.scalar(&value)
}

/// The arguments of one cursor bounds computation.
pub(crate) struct CursorBoundsRequest<'py> {
    pub(crate) snapshot: Bound<'py, PyAny>,
    pub(crate) replay: ReplayInputs<'py>,
    pub(crate) cursor_grain: Bound<'py, PyAny>,
    /// The start and end cursor overrides, None when not given.
    pub(crate) overrides: (Bound<'py, PyAny>, Bound<'py, PyAny>),
    pub(crate) is_microbatch: bool,
    pub(crate) maximum_start_policy: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(name = "compute_cursor_bounds", signature = (**kwargs))]
pub(crate) fn compute_cursor_bounds_keywords<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "compute_cursor_bounds",
        kwargs,
        (
            &[
                "cursor_snapshot",
                "cursor_type",
                "cursor_start",
                "lookback",
                "backfill_duration",
                "start_cursor_override",
                "end_cursor_override",
                "is_microbatch",
            ],
            &["cursor_grain", "maximum_start_policy"],
        ),
    )?;
    compute_cursor_bounds(
        py,
        CursorBoundsRequest {
            snapshot: args.value("cursor_snapshot")?,
            replay: ReplayInputs::read(&args)?,
            cursor_grain: args.value("cursor_grain")?,
            overrides: (
                args.value("start_cursor_override")?,
                args.value("end_cursor_override")?,
            ),
            is_microbatch: args.flag("is_microbatch")?,
            maximum_start_policy: args.value("maximum_start_policy")?,
        },
    )
}

/// The cursor bounds of `request`, or None when its snapshot has no watermarks.
pub(crate) fn compute_cursor_bounds<'py>(
    py: Python<'py>,
    request: CursorBoundsRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let CursorBoundsRequest {
        snapshot,
        replay,
        cursor_grain,
        overrides: (start_override, end_override),
        is_microbatch,
        maximum_start_policy,
    } = request;
    if is_microbatch {
        let sentinel = host_entry(py, ExecutorHost::BoundSentinel)?;
        return new_record_with(
            py,
            RecordId::CursorBounds,
            &[
                ("start", native_field(&sentinel, "START")?),
                ("end", native_field(&sentinel, "END")?),
            ],
        );
    }
    if !native_field(&snapshot, "watermarks_available")?.is_truthy()? {
        return Ok(py.None().into_bound(py));
    }
    let session = CursorSession::new(py)?;
    let cursor_type: Option<String> = replay.cursor_type.extract()?;
    let grain = session.grain(&cursor_grain)?;
    let kind = CursorKind {
        cursor_type: cursor_type.as_deref(),
        grain,
    };
    let Some((mut start, mut end)) = session.checked(raw_bounds(
        &read_snapshot(&session, &snapshot)?,
        &kind,
        &session,
    ))?
    else {
        return Ok(py.None().into_bound(py));
    };
    let parse_type = string(py, cursor_type.as_deref().unwrap_or("timestamp"));
    if !start_override.is_none() {
        start = required_scalar(&session, &start_override, &parse_type)?;
    }
    if !end_override.is_none() {
        let value = required_scalar(&session, &end_override, &parse_type)?;
        end = session.checked(exclusive_end_override(&value))?;
    }
    let replayed = apply_typed_cursor_replay_policy(
        (
            &session.python_scalar(&start)?,
            &session.python_scalar(&end)?,
        ),
        &replay,
        !start_override.is_none(),
    )?;
    let bounds = new_record_with(
        py,
        RecordId::CursorBounds,
        &[("start", replayed), ("end", session.python_scalar(&end)?)],
    )?;
    let policy = if maximum_start_policy.is_truthy()? {
        maximum_start_policy
    } else {
        new_record(py, RecordId::MaximumStartPolicyInputs, (), None)?
    };
    apply_maximum_start_policy(
        bounds,
        snapshot,
        policy,
        (&replay, &cursor_grain),
        !start_override.is_none(),
    )
}
