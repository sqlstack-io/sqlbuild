//! The refusals of a `--run-on local` run: the full report in its file, a summary or the full text printed.

use std::fs;
use std::io;
use std::path::Path;

use crate::cli_text::models::CliStyle;
use crate::run_on::_helpers::summary::render_refusal_summary;
use crate::run_on::main::render_refusal_report::render_refusal_report;
use crate::run_on::models::RunOnDecision;

/// Write every refusal to `project_dir/file`, removing a stale one; print the full text under `--verbose` or when the file can't be written (with a note why), else the summary.
pub fn local_refusal_report(
    decisions: &[RunOnDecision],
    (verbose, nouns): (bool, (&str, &str)),
    (columns, style): (Option<usize>, CliStyle),
    (project_dir, file): (&Path, &str),
) -> String {
    let path = project_dir.join(file);
    let full: String = render_refusal_report(
        decisions,
        (true, true),
        nouns,
        (None, CliStyle { use_color: false }),
    );
    if full.is_empty() {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                format!("\nnote: couldn't remove the stale {file}: {error}\n")
            }
            _ => String::new(),
        };
    }
    let written: io::Result<()> = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, full.trim_start()));
    if let Err(error) = written {
        let report: String =
            render_refusal_report(decisions, (true, true), nouns, (columns, style));
        return format!("{report}\nnote: couldn't write {file}: {error}\n");
    }
    if verbose {
        return render_refusal_report(decisions, (true, true), nouns, (columns, style));
    }
    render_refusal_summary(decisions, (nouns, file), (columns, style))
}
