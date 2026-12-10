//! Public traits and type aliases of project snapshot.

use crate::project_snapshot::models::WorkerBuild;
use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use serde_json::Value;
use sqlbuild_orchestration::declarations::models::ResolvedConcurrency;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Node keys by snapshot node key, such as the models each test checks.
pub type NodeKeys = BTreeMap<String, Vec<String>>;

/// A claimed run's worker build and the project inputs it verified against the frozen snapshot.
pub type VerifiedRun<'a, 'py> = (Arc<WorkerBuild>, &'a Bound<'py, PyAny>);

/// The project's resolved concurrency, its discovered inputs and its effective target, which decide each published job's settings.
pub type PublishedSettings<'a, 'py> = (
    ResolvedConcurrency,
    (&'a Bound<'py, PyAny>, Option<&'a str>),
);

/// Each provider's consumers, as `{kind, name}` documents, and the snapshot nodes that run them, by provider name.
pub(crate) type ProviderConsumers = (
    BTreeMap<String, Vec<Value>>,
    BTreeMap<String, BTreeSet<String>>,
);
