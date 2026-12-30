//! `sqb metrics compile`: validate the semantics, print a metric query's SQL, or print a view's export statements.

use crate::bindings::_helpers::query_command::metrics::{
    PROJECT_INVALID, QUERY_INVALID, USAGE_ERROR,
};
use sqlmetric::context::models::ContextValue;
use sqlmetric::context::types::QueryContext;
use sqlmetric::diagnostics::models::Diagnostic;
use sqlmetric::diagnostics::types::Severity;
use sqlmetric::ir::models::SemanticProject;
use sqlmetric::planner::models::{DialectSql, MetricQuery, PlannedExport, PlannedQuery};
use sqlmetric::planner::types::Dialect;
use sqlmetric::project::models::LoadedProject;
use sqlmetric::render::types::OutputFormat;

/// A metric query's flags, as `sqb metrics compile` takes them.
#[derive(Debug, Default)]
pub(crate) struct QueryFlags {
    pub sql: Option<String>,
    pub view: Option<String>,
    pub metrics: Vec<String>,
    pub group_by: Vec<String>,
    pub filters: Vec<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub context: Vec<String>,
    pub dialect: Dialect,
}

impl QueryFlags {
    /// Whether any flag asks a query, so `compile` plans one instead of only validating.
    pub(crate) fn is_set(&self) -> bool {
        self.sql.is_some()
            || self.view.is_some()
            || !self.metrics.is_empty()
            || !self.group_by.is_empty()
            || !self.filters.is_empty()
            || self.start_time.is_some()
            || self.end_time.is_some()
    }
}

/// The text one command writes to each stream, and its exit code.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

impl Outcome {
    /// Nothing written yet, ending with `code`.
    pub(crate) fn failed(stderr: String, code: i32) -> Self {
        Self {
            stdout: String::new(),
            stderr,
            code,
        }
    }
}

/// The context `entries` give: a JSON number or boolean keeps its type, a JSON string such as `"12"` is its text, and anything else is text; a key may be given once.
pub(crate) fn query_context(entries: &[String]) -> Result<QueryContext, String> {
    let pairs: Vec<(String, ContextValue)> = entries
        .iter()
        .map(|entry| context_pair(entry))
        .collect::<Result<_, _>>()?;
    let context: QueryContext = pairs.iter().cloned().collect();
    if context.len() < pairs.len() {
        return Err("error: --context names a key twice\n".to_owned());
    }
    Ok(context)
}

/// One `KEY=VALUE` as its key and typed value.
fn context_pair(entry: &str) -> Result<(String, ContextValue), String> {
    match entry.split_once('=') {
        Some((key, value)) if !key.is_empty() => Ok((key.to_owned(), typed_value(value))),
        _ => Err(format!(
            "error: --context takes KEY=VALUE, not \"{entry}\"\n"
        )),
    }
}

/// A `--context` value: a JSON number or boolean keeps its type, a JSON string is its text, and anything else is text.
fn typed_value(value: &str) -> ContextValue {
    match serde_json::from_str::<serde_json::Value>(value) {
        Ok(serde_json::Value::Bool(flag)) => ContextValue::Boolean(flag),
        Ok(serde_json::Value::String(text)) => ContextValue::Text(text),
        Ok(serde_json::Value::Number(number)) => match number.as_i64() {
            Some(integer) => ContextValue::Integer(integer),
            None => ContextValue::Decimal(value.to_owned()),
        },
        _ => ContextValue::Text(value.to_owned()),
    }
}

/// Whether any diagnostic is an error.
fn has_error(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

/// The diagnostics to stderr in text, and a one-line summary or its JSON to stdout; fails when any is an error.
pub(crate) fn validate(loaded: &LoadedProject, format: OutputFormat) -> Outcome {
    let diagnostics: Vec<Diagnostic> = sqlmetric::project_diagnostics(loaded);
    Outcome {
        stderr: match format {
            OutputFormat::Text => sqlmetric::render_diagnostics(&diagnostics),
            OutputFormat::Json => String::new(),
        },
        stdout: sqlmetric::render_summary(&loaded.project, &diagnostics, format),
        code: if has_error(&diagnostics) {
            PROJECT_INVALID
        } else {
            0
        },
    }
}

/// The statements writing `view`'s export, or the problems that stop it.
pub(crate) fn compile_export(
    loaded: &LoadedProject,
    (view, dialect, format): (&str, Dialect, OutputFormat),
) -> Outcome {
    if dialect != Dialect::Duckdb {
        return Outcome::failed(
            "error: --export writes DuckDB statements; --dialect only chooses what a compiled query writes\n"
                .to_owned(),
            USAGE_ERROR,
        );
    }
    let problems: Vec<Diagnostic> = sqlmetric::project_diagnostics(loaded);
    let mut stderr: String = sqlmetric::render_diagnostics(&problems);
    if has_error(&problems) {
        return Outcome::failed(stderr, PROJECT_INVALID);
    }
    match sqlmetric::plan_export(&loaded.project, view) {
        Ok(planned) => {
            let planned: PlannedExport = planned;
            Outcome {
                stdout: sqlmetric::render_export(&planned, format),
                stderr,
                code: 0,
            }
        }
        Err(diagnostics) => {
            stderr.push_str(&sqlmetric::render_diagnostics(&diagnostics));
            Outcome::failed(stderr, QUERY_INVALID)
        }
    }
}

/// The SQL answering the query in its dialect, or the problems that stop it.
pub(crate) fn compile_query(
    loaded: &LoadedProject,
    flags: &QueryFlags,
    format: OutputFormat,
) -> Outcome {
    let (mut stderr, planned) = match planned(loaded, flags, &loaded.project) {
        (stderr, Ok(planned)) => (stderr, planned),
        (stderr, Err(code)) => return Outcome::failed(stderr, code),
    };
    match sqlmetric::to_dialect(&planned, flags.dialect) {
        Ok(written) => {
            let written: DialectSql = written;
            Outcome {
                stdout: sqlmetric::render_compiled(&planned, &written, format),
                stderr,
                code: 0,
            }
        }
        Err(diagnostic) => {
            stderr.push_str(&sqlmetric::render_diagnostics(&[diagnostic]));
            Outcome::failed(stderr, QUERY_INVALID)
        }
    }
}

/// What to write to stderr, and the query `flags` ask planned over `loaded`, or the exit code saying why there is none.
pub(crate) fn planned(
    loaded: &LoadedProject,
    flags: &QueryFlags,
    project: &SemanticProject,
) -> (String, Result<PlannedQuery, i32>) {
    let shaped: bool = flags.view.is_some()
        || !flags.metrics.is_empty()
        || !flags.group_by.is_empty()
        || !flags.filters.is_empty()
        || flags.start_time.is_some()
        || flags.end_time.is_some();
    if flags.sql.is_some() && shaped {
        let message: &str = "error: --sql takes no --view, --metrics, --group-by, --where, \
             --start-time or --end-time; the semantic SQL says all of it\n";
        return (message.to_owned(), Err(USAGE_ERROR));
    }
    if flags.metrics.is_empty() && flags.view.is_none() && flags.sql.is_none() {
        let message: &str = "error: a metric query needs --metrics, --view or --sql; --group-by, \
             --where, --start-time and --end-time only shape one\n";
        return (message.to_owned(), Err(USAGE_ERROR));
    }
    let problems: Vec<Diagnostic> = sqlmetric::project_diagnostics(loaded);
    let mut stderr: String = sqlmetric::render_diagnostics(&problems);
    if has_error(&problems) {
        return (stderr, Err(PROJECT_INVALID));
    }
    let context: QueryContext = match query_context(&flags.context) {
        Ok(context) => context,
        Err(message) => {
            stderr.push_str(&message);
            return (stderr, Err(QUERY_INVALID));
        }
    };
    let outcome = match &flags.sql {
        Some(sql) => sqlmetric::plan_sql(project, sql, &context),
        None => match metric_query(flags, context) {
            Ok(query) => sqlmetric::plan_query(project, &query),
            Err(message) => {
                stderr.push_str(&message);
                return (stderr, Err(QUERY_INVALID));
            }
        },
    };
    match outcome {
        Ok(planned) => (stderr, Ok(planned)),
        Err(diagnostics) => {
            stderr.push_str(&sqlmetric::render_diagnostics(&diagnostics));
            (stderr, Err(QUERY_INVALID))
        }
    }
}

/// The metric query the structured flags ask, or why a `--where` cannot be read.
fn metric_query(flags: &QueryFlags, context: QueryContext) -> Result<MetricQuery, String> {
    let filters: Vec<String> = flags
        .filters
        .iter()
        .map(|filter| {
            sqlmetric::translate_where(filter)
                .map_err(|message| format!("error: --where {message}\n"))
        })
        .collect::<Result<_, _>>()?;
    Ok(MetricQuery {
        view: flags.view.clone(),
        metrics: flags.metrics.clone(),
        group_by: flags.group_by.clone(),
        filters,
        start_time: flags.start_time.clone(),
        end_time: flags.end_time.clone(),
        context,
        order_by: Vec::new(),
        limit: None,
    })
}
