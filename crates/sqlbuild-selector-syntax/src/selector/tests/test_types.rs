pub(super) struct CorpusTestCase {
    pub(super) description: &'static str,
    pub(super) inputs: &'static [&'static str],
    pub(super) expected_corpus: &'static str,
}
