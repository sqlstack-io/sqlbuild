//! Shapes command connection code passes around.

use std::collections::BTreeMap;

/// A target's warehouse names, each with its warehouse and the file defining it.
pub type WarehouseNames = BTreeMap<String, (String, &'static str)>;
