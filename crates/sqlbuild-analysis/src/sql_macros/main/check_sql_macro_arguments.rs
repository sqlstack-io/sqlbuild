use rayon::ThreadPool;
use rayon::iter::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};

use crate::analysis_route::models::ParseFacts;
use crate::sql_macros::_helpers::typing::probes::{
    ProbePlan, check_findings, model_probes, probe_plan,
};
use crate::sql_macros::models::{SqlMacroCheck, SqlMacroFinding};
use crate::sql_macros::types::{ArgumentCheckInput, ProbeColumns};

/// Each model's call arguments its analysed SQL shows do not fit, checked on `pool`.
#[must_use]
pub fn check_sql_macro_arguments(
    dialect: &str,
    models: &[ArgumentCheckInput<'_>],
    pool: &ThreadPool,
) -> Vec<Vec<SqlMacroFinding>> {
    pool.install(|| {
        let prefixes = ParseFacts::default();
        let plans: Vec<ProbePlan> = models
            .par_iter()
            .map(|(sql, _, checks)| probe_plan(sql, checks, dialect, &prefixes))
            .collect();
        let columns = model_probes(dialect, &plans, models);
        plans
            .par_iter()
            .zip(models)
            .zip(&columns)
            .map(|((plan, (_, _, checks)), columns)| model_findings(plan, checks, columns, dialect))
            .collect()
    })
}

fn model_findings(
    plan: &ProbePlan,
    checks: &[SqlMacroCheck],
    columns: &[ProbeColumns],
    dialect: &str,
) -> Vec<SqlMacroFinding> {
    checks
        .iter()
        .zip(&plan.evidence)
        .flat_map(|(check, evidence)| check_findings((check, evidence), columns, dialect))
        .collect()
}
