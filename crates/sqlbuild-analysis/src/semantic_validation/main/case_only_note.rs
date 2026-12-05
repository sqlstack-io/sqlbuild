/// Why `name` is unknown in `table`, which declares it as `declared`, only in another case.
pub(crate) fn case_only_note(name: &str, table: &str, declared: &str) -> String {
    crate::semantic_validation::_helpers::diagnostics::case_only_note(name, table, declared)
}
