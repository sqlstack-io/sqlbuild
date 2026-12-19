//! Which metric a reference names: a model's own, a semantic file's, or the one model metric of that name.

use crate::semantic_files::models::SemanticFiles;
use crate::semantic_layer::constants::QUALIFY_HELP;
use crate::semantic_layer::models::LayerModel;

/// Why a metric reference names nothing, and how to fix it.
pub(crate) type Unresolved = (String, Option<String>);

/// The metrics a project declares, by where they are declared.
pub(crate) struct MetricNames<'a> {
    pub(crate) models: &'a [LayerModel],
    pub(crate) files: &'a SemanticFiles,
}

/// Whether `model`'s header declares a metric called `name`.
fn declares_metric(model: &LayerModel, name: &str) -> bool {
    model
        .semantics
        .model
        .metrics
        .iter()
        .map(|metric| metric.name.as_str())
        .any(|declared| declared == name)
}

impl MetricNames<'_> {
    /// The models whose headers declare a metric called `name`.
    fn owners(&self, name: &str) -> Vec<&str> {
        self.models
            .iter()
            .filter(|model| declares_metric(model, name))
            .map(|model| model.name.as_str())
            .collect()
    }

    /// Why `reference`, read in the header of `model` or in a semantic file when `None`, names no metric.
    pub(crate) fn unresolved(&self, reference: &str, model: Option<&str>) -> Option<Unresolved> {
        if let Some((owner, name)) = reference.rsplit_once('.') {
            return (!self.owners(name).contains(&owner)).then(|| {
                (
                    format!("names metric '{reference}', which model '{owner}' does not declare"),
                    None,
                )
            });
        }
        let in_files: bool = self
            .files
            .metrics
            .iter()
            .any(|metric| metric.name == reference);
        let owners: Vec<&str> = self.owners(reference);
        match model {
            Some(model) if in_files || owners.contains(&model) => None,
            Some(model) => Some((
                format!(
                    "names metric '{reference}', which neither model '{model}' nor a semantic file declares"
                ),
                Some("name another model's metric as <model>.<metric>".to_owned()),
            )),
            None if in_files || owners.len() == 1 => None,
            None if owners.is_empty() => Some((
                format!("names metric '{reference}', which no model or semantic file declares"),
                None,
            )),
            None => Some((
                format!(
                    "names metric '{reference}', which models {} each declare",
                    owners
                        .iter()
                        .map(|owner| format!("'{owner}'"))
                        .collect::<Vec<String>>()
                        .join(" and ")
                ),
                Some(QUALIFY_HELP.to_owned()),
            )),
        }
    }
}
