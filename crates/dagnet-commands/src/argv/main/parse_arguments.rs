use crate::argv::models::{ArgvOutcome, Exit, Namespace, ParserSpec, Run, Value};
use crate::argv::types::KnownArgs;

/// Apply the host's post-parse rules only after the command table accepts the arguments.
pub fn parse_arguments(
    mut run: Run<'_>,
    (parser, defaults): (&ParserSpec, Vec<(String, Value)>),
    argv: &[String],
    normalize: impl FnOnce(&mut Run<'_>, &ParserSpec, KnownArgs) -> Result<Namespace, Exit>,
) -> ArgvOutcome {
    let namespace: Namespace = Namespace {
        entries: defaults,
        unrecognized: None,
    };
    let parsed: Result<Namespace, i64> = run
        .parse_known_args(parser, argv.to_vec(), namespace)
        .and_then(|known| normalize(&mut run, parser, known))
        .map_err(|exit| exit.0);
    ArgvOutcome {
        writes: run.writes,
        parsed,
        usage_failure: run.usage_failure,
        given: run.given,
    }
}
