pub(super) struct NodeSelectorTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_names: Result<&'static [&'static str], SelectorFailure>,
}

pub(super) struct RunSelectionTestCase {
    pub(super) description: &'static str,
    pub(super) select: &'static [&'static str],
    pub(super) exclude: &'static [&'static str],
    pub(super) expected_selection: Result<ExpectedRun, SelectorFailure>,
}

pub(super) struct InventoryTestCase {
    pub(super) description: &'static str,
    pub(super) relative_path: &'static str,
    pub(super) expected_folder: &'static str,
}

/// `(sql keys, python node names)` a run selects.
pub(super) type ExpectedRun = (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

/// `(code, message)` of the `PlannerInputError` Python raises.
pub(super) type SelectorFailure = (&'static str, &'static str);

pub(super) struct RoundTripTestCase {
    pub(super) description: &'static str,
    /// `(name, kind, upstream Python nodes, SQL reads)` of each Python node.
    pub(super) nodes: &'static [RoundTripNodeSpec],
    pub(super) allow_warehouse_round_trips: bool,
    pub(super) select: &'static [&'static str],
    pub(super) expected_selection: Result<ExpectedRun, (&'static str, &'static str, &'static str)>,
}

/// `(name, kind, upstream Python nodes, SQL reads)`.
pub(super) type RoundTripNodeSpec = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

pub(super) struct LoadRoundTripTestCase {
    pub(super) description: &'static str,
    /// `(name, kind, upstream Python nodes, SQL reads)` of each Python node.
    pub(super) nodes: &'static [RoundTripNodeSpec],
    /// The Python nodes the load `orders_file` depends on.
    pub(super) load_deps: &'static [&'static str],
    pub(super) allow_warehouse_round_trips: bool,
    pub(super) expected_error: Option<&'static str>,
}

pub(super) struct CycleTestCase {
    pub(super) description: &'static str,
    /// `(name, kind, upstream Python nodes, SQL reads)` of each Python node.
    pub(super) nodes: &'static [RoundTripNodeSpec],
    /// Whether the `partner_scores` source names `partner_scores` as its loader.
    pub(super) filled: bool,
    pub(super) allow_warehouse_round_trips: bool,
    pub(super) expected_error: Option<&'static str>,
}

pub(super) struct GroupOverlapTestCase {
    pub(super) description: &'static str,
    /// `(job, select terms, exclude terms)` of each member.
    pub(super) members: &'static [(
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    )],
    /// `((node key, tag), table)` of each tag a node inherits.
    pub(super) inherited: &'static [((&'static str, &'static str), &'static str)],
    /// The lines before the hint, or `None` when no node has two builders.
    pub(super) expected_lines: Option<&'static [&'static str]>,
}

pub(super) struct LargeOverlapTestCase {
    pub(super) description: &'static str,
    /// Members that each select every node by one shared tag.
    pub(super) members: usize,
    /// How many models each member also names as a term of its own, the deepest of the chain.
    pub(super) named_terms: usize,
    /// Models on one chain, each tagged with the shared tag.
    pub(super) models: usize,
    pub(super) expected_lines: usize,
    /// Selections evaluated (each member once, then each of its terms once), the keys they built, and project validations (each member once, never a term).
    pub(super) expected_work: (usize, usize, usize),
}
