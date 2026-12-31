//! Where DuckDB SQL names a relative file path, or one SQLBuild can't resolve.

use sqlbabel_parse::dialect_tokens;
use sqlbabel_syntax::Dialect;
use sqlbabel_syntax::tokens::models::Token;

use crate::file_paths::_helpers::prefilter::may_name_files;
use crate::file_paths::_helpers::sites::{CharText, sites};
use crate::file_paths::constants::FILE_PATH_DIALECTS;
use crate::file_paths::models::FilePathSite;

/// The relative and unspliceable file path sites of `sql` in `dialect`, by character range in the order written; none outside DuckDB and MotherDuck, or when the SQL can't be scanned.
#[must_use]
pub fn file_path_sites(dialect: &str, sql: &str) -> Vec<FilePathSite> {
    if !FILE_PATH_DIALECTS.contains(&dialect) || !may_name_files(sql) {
        return Vec::new();
    }
    let tokens: Vec<Token> = match dialect_tokens(sql, Dialect::DuckDB) {
        Ok(tokens) => tokens,
        Err(_) => return Vec::new(),
    };
    sites(&CharText::new(sql), &tokens)
}
