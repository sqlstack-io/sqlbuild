//! The registry of the `#[python_entry]` functions the linked binding crates define.

use crate::boundary::models::PythonEntry;

inventory::collect!(PythonEntry);
