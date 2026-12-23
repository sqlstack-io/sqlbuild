use std::collections::HashMap;
use std::rc::Rc;

use dagnet_core::text::main::python_casefold::python_casefold;
use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::required_columns::_helpers::queries::query_reads;
use crate::required_columns::_helpers::relations::{RelationMap, RelationReads, unique_reads};
use crate::required_columns::constants::TABLE_FUNCTION_STUB_PREFIX;
use crate::required_columns::errors::RequiredColumnsError;
use crate::required_columns::models::{ColumnRead, ReferenceInput};
use crate::semantic_validation::main::normalize::normalize_analysis_sql;
use crate::semantic_validation::models::NormalizationInput;

/// The external columns a query reads through its CTEs and subqueries; SQL `dialect`'s native parser cannot read whole reads none.
pub fn resolve_required_columns(
    query_sql: &str,
    references: &[ReferenceInput],
    dialect: Option<&str>,
) -> Result<Vec<ColumnRead>, RequiredColumnsError> {
    let AnalysisRoute::Native(module) = analysis_route(dialect) else {
        return Ok(Vec::new());
    };
    let sql: String = normalize_analysis_sql(NormalizationInput {
        sql: query_sql.to_owned(),
        dialect: dialect.unwrap_or_default().to_owned(),
        stubs: HashMap::new(),
        placeholders: HashMap::new(),
    })
    .map_err(RequiredColumnsError::Normalization)?;
    let Ok(parsed) = module.read_whole(&sql) else {
        return Ok(Vec::new());
    };
    let mut relations: RelationMap = RelationMap::default();
    for reference in references {
        let Some((resource_type, analysis_name)) = lineage_resource(reference) else {
            continue;
        };
        let relation: RelationReads = RelationReads {
            slots: Vec::new(),
            passthrough: vec![(resource_type.to_owned(), reference.name.clone())],
        };
        relations.insert(python_casefold(&analysis_name), Rc::new(relation));
    }
    let (_, required) = query_reads(
        &parsed,
        (&relations, &RelationMap::default()),
        module.profile().value_keywords(),
    );
    Ok(unique_reads(required))
}

/// A reference's lineage resource type and the relation name its query analyses as.
fn lineage_resource(reference: &ReferenceInput) -> Option<(&'static str, String)> {
    let resource_type: &'static str = match reference.kind.as_str() {
        "ref" => "model",
        "source" => "source",
        "seed" => "seed",
        "table_fn" => {
            let name: String = format!("{TABLE_FUNCTION_STUB_PREFIX}{}", reference.name);
            return Some(("table_fn", name));
        }
        _ => return None,
    };
    Some((resource_type, reference.name.clone()))
}
