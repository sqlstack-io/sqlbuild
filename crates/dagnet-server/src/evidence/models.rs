use std::collections::BTreeSet;
/// The Recall invocations of one run and the nodes it selected.
#[derive(Debug)]
pub struct RunRecallScope {
    pub(crate) namespaces: Vec<String>,
    pub(crate) selection: BTreeSet<String>,
}

impl RunRecallScope {
    /// The run's scheduler and worker invocations; a worker's nested ones share its name as a prefix.
    pub fn namespaces(&self) -> &[String] {
        &self.namespaces
    }

    /// A run's invocations, for reads that authorize nothing by node.
    pub const fn of_invocations(namespaces: Vec<String>) -> Self {
        Self {
            namespaces,
            selection: BTreeSet::new(),
        }
    }
}
