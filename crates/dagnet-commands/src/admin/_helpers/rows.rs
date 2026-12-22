//! An admin command's stdout without `--json`: a bare secret, or a read's plain rows.

use chrono::{DateTime, Utc};
use dagnet_auth::access::models::ServiceAccountSummary;
use dagnet_core::text::main::cell_len::cell_len;

use crate::admin::_helpers::summaries::{printable, role_text};
use crate::admin::constants::NO_VALUE;
use crate::admin::models::AdminDone;

/// Empty for a command that only did something, so nothing but a secret or a read reaches stdout.
pub(crate) fn stdout_text<R>(
    done: &AdminDone<R>,
    work_rows: impl FnOnce(&R, DateTime<Utc>) -> Vec<Vec<String>>,
) -> String {
    match done {
        AdminDone::TokenIssued { token, .. } | AdminDone::TokenRotated { token, .. } => {
            format!("{}\n", token.bearer)
        }
        AdminDone::AccountCreated { key: Some(key), .. } | AdminDone::KeyRotated { key, .. } => {
            format!("{key}\n")
        }
        AdminDone::WorkRead {
            record: Some(record),
            now,
            ..
        } => rows_text(work_rows(record, *now)),
        AdminDone::AccountsListed(accounts) => {
            rows_text(accounts.iter().map(account_row).collect())
        }
        _ => String::new(),
    }
}

/// Name, role, state, the prefixes of working keys and the ID.
fn account_row(account: &ServiceAccountSummary) -> Vec<String> {
    let prefixes: Vec<&str> = account.keys.iter().map(|key| key.prefix.as_str()).collect();
    vec![
        account.name.clone(),
        role_text(account.role),
        if account.disabled_at.is_some() {
            "disabled"
        } else {
            "active"
        }
        .to_owned(),
        if prefixes.is_empty() {
            NO_VALUE.to_owned()
        } else {
            prefixes.join(",")
        },
        account.principal_id.to_string(),
    ]
}

/// Columns two spaces apart, with no header and one line per row.
fn rows_text(rows: Vec<Vec<String>>) -> String {
    let cells: Vec<Vec<String>> = rows.iter().map(|row| printable_row(row)).collect();
    let mut widths: Vec<usize> = Vec::new();
    for row in &cells {
        widths.resize(widths.len().max(row.len()), 0);
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell_len(cell));
        }
    }
    let mut text: String = String::new();
    for row in &cells {
        let mut line: String = String::new();
        for (width, cell) in widths.iter().zip(row) {
            line.push_str(cell);
            line.push_str(&" ".repeat(width - cell_len(cell) + 2));
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

fn printable_row(row: &[String]) -> Vec<String> {
    row.iter().map(|cell| printable(cell)).collect()
}
