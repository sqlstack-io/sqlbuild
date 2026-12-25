//! The function language fingerprinted like a query.

/// The function language whose definitions are fingerprinted like queries.
pub(crate) const SQL_FUNCTION_LANGUAGE: &str = "sql";

/// Characters Unity Catalog refuses in a table name, quoted or not; control characters too.
pub(crate) const UNITY_CATALOG_REFUSED_CHARACTERS: &str = " ./";
/// Unity Catalog's rule for the names it holds, as Databricks states it.
pub(crate) const UNITY_CATALOG_RULE: &str =
    "names cannot contain spaces, periods, forward slashes, or control characters";
