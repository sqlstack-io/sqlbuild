//! Type aliases of Python-aware selection.

use std::collections::{BTreeMap, BTreeSet};

use crate::assembly::project::types::ObjectKey;
use sqlbuild_selector_syntax::selector::errors::SelectorError;

/// Each job selection resolved so far on one graph, by its selector and exclude tokens.
pub type JobResolutions =
    BTreeMap<(Vec<String>, Vec<String>), Result<BTreeSet<ObjectKey>, SelectorError>>;
