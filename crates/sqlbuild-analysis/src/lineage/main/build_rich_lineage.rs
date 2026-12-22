//! Rich column lineage, read by the request dialect's native analysis module.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::lineage::_helpers::rich_lineage::{outcomes_in_order, rich_model_lineage};
use crate::lineage::models::{RichLineageOutcome, RichLineageRequest};
use crate::semantic_validation::main::new_analysis_pool::new_analysis_pool;

/// One outcome per model, in request order, each skipped, as compile's P026 reports, when no native module reads the dialect; a parser panic fails the whole request.
pub fn build_rich_lineage(request: &RichLineageRequest) -> Result<Vec<RichLineageOutcome>, String> {
    if request.models.is_empty() {
        return Ok(Vec::new());
    }
    let AnalysisRoute::Native(dialect) = analysis_route(Some(&request.dialect)) else {
        let reason: String = format!("no native parser reads the {} dialect", request.dialect);
        return Ok(request
            .models
            .iter()
            .map(|_| RichLineageOutcome::Skipped(reason.clone()))
            .collect());
    };
    new_analysis_pool()?.install(|| {
        outcomes_in_order(&request.models, |model| {
            rich_model_lineage(dialect, model, &request.schema)
        })
    })
}
