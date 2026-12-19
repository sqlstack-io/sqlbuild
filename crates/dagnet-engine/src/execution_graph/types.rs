//! Shapes the execution graph's decisions take as plain tuples.

use crate::execution_graph::models::{Outcome, SkipCause};

/// One node another build ran: how it ended and, when it did not run, the root that held it back there and why.
pub type Seed<'a> = (&'a str, Outcome, Option<(&'a str, SkipCause)>);
