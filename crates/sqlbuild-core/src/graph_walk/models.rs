//! What a deferred-clone walk selects, may clone, and treats as a view.

/// Caller-owned selection and materialization predicates, and the ancestor kind to collect.
#[derive(Debug)]
pub struct ClonePolicy<P, C, V> {
    pub selected: P,
    pub clonable: C,
    pub view: V,
    pub skipped_views: bool,
}
