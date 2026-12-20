//! Refuse the first reference a model header or semantic file makes to something the project does not declare, as `DeclarationParseError` (D013).

use crate::models::DiscoveryFailure;
use crate::semantic_files::models::SemanticFiles;
use crate::semantic_layer::_helpers::dimensions::DimensionNames;
use crate::semantic_layer::_helpers::filters::{header_filter_problem, header_type_problem};
use crate::semantic_layer::_helpers::metrics::MetricNames;
use crate::semantic_layer::_helpers::problems::{
    file_metric_problem, header_problem, spine_problem, view_problem,
};
use crate::semantic_layer::_helpers::reach_problems::{
    file_metric_reach_problem, view_reach_problem,
};
use crate::semantic_layer::models::{LayerModel, TimeSpineSetting};

/// Refuse the first semantic reference to a column, metric, dimension or model the project does not declare, then the first a metric's model can't join to or whose type can't be aggregated.
pub fn check_semantic_layer(
    models: &[LayerModel],
    files: &SemanticFiles,
    (spine, project_models): (Option<&TimeSpineSetting>, &[String]),
) -> Result<(), DiscoveryFailure> {
    let metrics = MetricNames { models, files };
    let dimensions = DimensionNames { models };
    let names = (&metrics, &dimensions);
    let problem: Option<DiscoveryFailure> = models
        .iter()
        .find_map(|model| header_problem(model, &metrics))
        .or_else(|| {
            files
                .metrics
                .iter()
                .find_map(|declared| file_metric_problem(declared, names))
        })
        .or_else(|| {
            files
                .views
                .iter()
                .find_map(|declared| view_problem(declared, names))
        })
        .or_else(|| spine.and_then(|spine| spine_problem(spine, project_models)))
        .or_else(|| {
            models.iter().find_map(|model| {
                header_filter_problem(model).or_else(|| header_type_problem(model))
            })
        })
        .or_else(|| {
            files
                .metrics
                .iter()
                .find_map(|declared| file_metric_reach_problem(declared, names))
        })
        .or_else(|| {
            files
                .views
                .iter()
                .find_map(|declared| view_reach_problem(declared, names))
        });
    problem.map_or(Ok(()), Err)
}
