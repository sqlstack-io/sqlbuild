//! Shapes the semantic layer's checks pass between them.

use dagnet_project::orchestration_files::models::FilePosition;

/// Where a problem is reported: a file and a position in it.
pub(crate) type Site<'a> = (&'a str, FilePosition);
