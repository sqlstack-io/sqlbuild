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
        self.homes_within(reference, scope, 0)
    }

    fn homes_within(
        &self,
        reference: &str,
        scope: Option<&str>,
        depth: usize,
    ) -> Option<Vec<String>> {
        if depth > MAX_METRIC_DEPTH {
            return None;
        }
        let model_named = |name: &str| self.models.iter().find(|model| model.name == name);
        if let Some((owner, name)) = reference.rsplit_once('.') {
            return self.header_homes(model_named(owner)?, name, depth);
        }
        if let Some(model) = scope.and_then(model_named)
            && declared(model, reference).is_some()
        {
            return self.header_homes(model, reference, depth);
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
            let names = entry
                .metric
                .iter()
                .cloned()
                .chain(entry.expr.iter().flat_map(|expr| read_names(expr)));
            return union(
                names
                    .map(|name| self.homes_within(&name, None, depth + 1))
                    .collect::<Vec<_>>(),
            );
        }
        let mut owners = self
            .models
            .iter()
            .filter(|model| declared(model, reference).is_some());
        match (owners.next(), owners.next()) {
            (Some(model), None) => self.header_homes(model, reference, depth),
            _ => None,
        }
    }

    /// The models whose rows `model`'s header metric `name` aggregates.
    fn header_homes(&self, model: &LayerModel, name: &str, depth: usize) -> Option<Vec<String>> {
        let scope: Option<&str> = Some(&model.name);
        match &declared(model, name)?.kind {
            MetricKind::Aggregation { .. } => Some(vec![model.name.clone()]),
            MetricKind::Derived { expr } => union(
                read_names(expr)
                    .iter()
                    .map(|name| self.homes_within(name, scope, depth + 1))
                    .collect::<Vec<_>>(),
            ),
            MetricKind::Offset { metric, .. } => self.homes_within(metric, scope, depth + 1),
        }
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
