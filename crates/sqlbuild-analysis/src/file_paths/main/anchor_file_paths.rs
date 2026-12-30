//! DuckDB SQL with the project root written in front of each relative file path.

use std::borrow::Cow;

use crate::file_paths::_helpers::sites::CharText;
use crate::file_paths::main::file_path_sites::file_path_sites;
use crate::file_paths::models::FilePathSite;

/// `sql` with `root` written in front of each relative file path literal, so DuckDB reads and writes them under the project; `sql` itself when it has none.
#[must_use]
pub fn anchor_file_paths<'a>(sql: &'a str, root: &str) -> Cow<'a, str> {
    let sites: Vec<FilePathSite> = file_path_sites("duckdb", sql);
    if !sites
        .iter()
        .any(|site| matches!(site, FilePathSite::Relative { .. }))
    {
        return Cow::Borrowed(sql);
    }
    let text: CharText<'_> = CharText::new(sql);
    let prefix: String = format!(
        "{}/",
        root.trim_end_matches(['/', '\\']).replace('\'', "''")
    );
    let mut anchored: String = String::with_capacity(sql.len() + prefix.len() * sites.len());
    let mut written: usize = 0;
    for site in &sites {
        let FilePathSite::Relative { start, .. } = site else {
            continue;
        };
        let after_quote: usize = text.byte(*start) + 1;
        if after_quote <= written {
            continue;
        }
        anchored.push_str(&sql[written..after_quote]);
        anchored.push_str(&prefix);
        written = after_quote;
    }
    anchored.push_str(&sql[written..]);
    Cow::Owned(anchored)
}
