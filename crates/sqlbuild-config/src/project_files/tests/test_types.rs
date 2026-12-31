/// A path in the joined document and the file and line expected to have written it.
pub(crate) type ExpectedOrigin = (&'static [&'static str], Option<(&'static str, usize)>);

pub(crate) struct CombineTestCase {
    pub(crate) description: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) expected_document: &'static str,
    pub(crate) expected_files: &'static [&'static str],
    pub(crate) expected_origins: &'static [ExpectedOrigin],
}

pub(crate) struct CombineFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) expected_message: &'static str,
}
