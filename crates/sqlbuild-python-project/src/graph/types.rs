//! Type aliases of the project graph.

/// `(name, loader)` of a source, the loader that fills it if one does.
pub type SourceLoader = (String, Option<String>);
