//! Public type aliases of planner resolution.

use pyo3::prelude::{Bound, PyAny};

/// A model's resolved cursor start and end; either may be `None`.
pub type CursorBounds<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>);

/// A cursor type, lookback and backfill duration as given; each is read where the replay policy uses it.
pub type ReplayValues<'a, 'py> = (
    &'a Bound<'py, PyAny>,
    &'a Bound<'py, PyAny>,
    &'a Bound<'py, PyAny>,
);
