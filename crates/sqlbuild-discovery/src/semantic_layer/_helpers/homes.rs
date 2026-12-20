//! The models a metric's rows come from, which every dimension read with it must be joined to.

use sqlbuild_model_config::semantic_layer::models::{MetricKind, SemanticMetric};

use crate::semantic_layer::_helpers::expressions::read_names;
use crate::semantic_layer::_helpers::metrics::MetricNames;
use crate::semantic_layer::constants::MAX_METRIC_DEPTH;
use crate::semantic_layer::models::LayerModel;

/// The union of `parts`, or `None` when any part's models are unknown.
fn union(parts: impl IntoIterator<Item = Option<Vec<String>>>) -> Option<Vec<String>> {
    let mut models: Vec<String> = Vec::new();
    for part in parts {
        models.extend(part?);
    }
    models.sort();
    models.dedup();
    Some(models)
}

impl MetricNames<'_> {
    /// The models whose rows `reference` aggregates, read in the header of `scope` or in a semantic file when `None`; `None` when they can't be told, such as for a semantic file metric with its own `agg`.
    pub(crate) fn homes(&self, reference: &str, scope: Option<&str>) -> Option<Vec<String>> {
        self.homes_within(reference, scope, &mut Vec::new())
    }

    fn homes_within(
        &self,
        reference: &str,
        scope: Option<&str>,
        expanding: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        if expanding.len() > MAX_METRIC_DEPTH {
            return None;
        }
        let model_named = |name: &str| self.models.iter().find(|model| model.name == name);
        if let Some((owner, name)) = reference.rsplit_once('.') {
            return self.header_homes(model_named(owner)?, name, expanding);
        }
        if let Some(model) = scope.and_then(model_named)
            && declared(model, reference).is_some()
        {
            return self.header_homes(model, reference, expanding);
        }
        if let Some(file) = self
            .files
            .metrics
            .iter()
            .find(|metric| metric.name == reference)
        {
            let entry = &file.entry;
            if entry.agg.is_some() {
                return None;
            }
            let mut names: Vec<String> = entry
                .metric
                .iter()
                .cloned()
                .chain(entry.expr.iter().flat_map(|expr| read_names(expr)))
                .collect();
            return self.expand(reference.to_owned(), &mut names, None, expanding);
        }
        let mut owners = self
            .models
            .iter()
            .filter(|model| declared(model, reference).is_some());
        match (owners.next(), owners.next()) {
            (Some(model), None) => self.header_homes(model, reference, expanding),
            _ => None,
        }
    }

    /// The models whose rows `model`'s header metric `name` aggregates.
    fn header_homes(
        &self,
        model: &LayerModel,
        name: &str,
        expanding: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        let mut names: Vec<String> = match &declared(model, name)?.kind {
            MetricKind::Aggregation { .. } => return Some(vec![model.name.clone()]),
            MetricKind::Derived { expr } => read_names(expr),
            MetricKind::Offset { metric, .. } => vec![metric.clone()],
        };
        let key: String = format!("{}.{name}", model.name);
        self.expand(key, &mut names, Some(&model.name), expanding)
    }

    /// The union of the models of each of `names`, read for the metric `key`; `None` when `key` is already being expanded, as in a metric that reads itself.
    fn expand(
        &self,
        key: String,
        names: &mut Vec<String>,
        scope: Option<&str>,
        expanding: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        if expanding.contains(&key) {
            return None;
        }
        names.sort();
        names.dedup();
        expanding.push(key);
        let parts: Vec<Option<Vec<String>>> = names
            .iter()
            .map(|name| self.homes_within(name, scope, expanding))
            .collect();
        expanding.pop();
        union(parts)
    }
}

/// `model`'s header metric called `name`.
fn declared<'a>(model: &'a LayerModel, name: &str) -> Option<&'a SemanticMetric> {
    model
        .semantics
        .model
        .metrics
        .iter()
        .find(|metric| metric.name == name)
}
