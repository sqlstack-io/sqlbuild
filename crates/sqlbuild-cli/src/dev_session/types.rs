//! The shapes a `sqb dev` session passes around.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use sqlbuild_core::screen_text::models::WarehouseState;
use sqlbuild_orchestration::runs::models::RunStatus;
use uuid::Uuid;

/// The runs seen so far and their last status.
pub(crate) type SeenRuns = HashMap<Uuid, RunStatus>;

/// A foreground connection that is still open.
pub(crate) type Connecting<'a> = Pin<Box<dyn Future<Output = WarehouseState> + Send + 'a>>;
