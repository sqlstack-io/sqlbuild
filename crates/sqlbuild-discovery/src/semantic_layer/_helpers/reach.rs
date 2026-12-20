//! Whether a dimension path joins, from each model whose metrics read it, to exactly one model that declares it.

use sqlbuild_model_config::semantic_layer::models::{EntityKind, SemanticEntity};

use crate::semantic_layer::_helpers::dimensions::{
    DimensionNames, declares_dimension, is_grain, owns_entity, target_model,
};
use crate::semantic_layer::_helpers::metrics::Unresolved;
use crate::semantic_layer::constants::{
    GRAINED_PATH_PARTS, METRIC_TIME, MIN_PATH_PARTS, PATH_SEPARATOR, REACH_HELP,
};
use crate::semantic_layer::models::LayerModel;

/// `models` as `'a'`, `'a' and 'b'`, or `'a', 'b' and 'c'`.
fn listed(models: &[&LayerModel]) -> String {
    let mut names: Vec<String> = models
        .iter()
        .map(|model| format!("'{}'", model.name))
        .collect();
    names.sort();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

impl<'a> DimensionNames<'a> {
    /// The models keyed by entity `name`: the model it is the own entity of, and the target of each foreign key it names.
    fn keyed_by(&self, name: &str) -> Vec<&'a LayerModel> {
        let mut keyed: Vec<&'a LayerModel> = self
            .models
            .iter()
            .filter(|model| owns_entity(model, name))
            .collect();
        let targets = self
            .models
            .iter()
            .flat_map(|model| &model.semantics.model.entities)
            .filter(|entity| entity.name == name && entity.kind == EntityKind::Foreign)
            .filter_map(target_model);
        for target in targets {
            if let Some(model) = self.model(&target)
                && !keyed.iter().any(|seen| seen.name == model.name)
            {
                keyed.push(model);
            }
        }
        keyed
    }

    /// The models joined to from `from` through each one's foreign key `entity`.
    fn joined(&self, from: &[&'a LayerModel], entity: &str) -> Vec<&'a LayerModel> {
        let mut next: Vec<&'a LayerModel> = Vec::new();
        let foreign = |candidate: &&SemanticEntity| {
            candidate.name == entity && candidate.kind == EntityKind::Foreign
        };
        for model in from {
            for key in model.semantics.model.entities.iter().filter(foreign) {
                if let Some(target) = target_model(key).and_then(|name| self.model(&name))
                    && !next.iter().any(|seen| seen.name == target.name)
                {
                    next.push(target);
                }
            }
        }
        next
    }

    /// The entities `reference` reads through, with the models keyed by its last entity that declare its dimension; a trailing grain is dropped when the whole path names none.
    fn read_through(&self, reference: &str) -> Option<(Vec<String>, Vec<&'a LayerModel>)> {
        let parts: Vec<&str> = reference.split(PATH_SEPARATOR).collect();
        if parts.first() == Some(&METRIC_TIME) || parts.len() < MIN_PATH_PARTS {
            return None;
        }
        let read = |parts: &[&str]| -> Option<(Vec<String>, Vec<&'a LayerModel>)> {
            let (dimension, entities) = parts.split_last()?;
            let declaring: Vec<&'a LayerModel> = self
                .keyed_by(entities.last()?)
                .into_iter()
                .filter(|model| declares_dimension(model, dimension))
                .collect();
            let entities: Vec<String> =
                entities.iter().map(|entity| (*entity).to_owned()).collect();
            Some((entities, declaring))
        };
        let whole = read(&parts)?;
        let grained: bool =
            parts.len() >= GRAINED_PATH_PARTS && parts.last().is_some_and(|last| is_grain(last));
        if whole.1.is_empty() && grained {
            return read(&parts[..parts.len() - 1]);
        }
        Some(whole)
    }

    /// Why `reference` doesn't join, from each model of `homes`, to the one model that declares it.
    pub(crate) fn reach_problem(&self, reference: &str, homes: &[String]) -> Option<Unresolved> {
        let (entities, declaring) = self.read_through(reference)?;
        let target: &LayerModel = match declaring.as_slice() {
            [] => return None,
            [target] => target,
            several => {
                return Some((
                    format!(
                        "names '{reference}', but models {} are each keyed by entity '{}' and declare it",
                        listed(several),
                        entities.last().map(String::as_str).unwrap_or_default()
                    ),
                    Some("name the foreign keys to each model differently in entities".to_owned()),
                ));
            }
        };
        for home in homes.iter().filter(|home| **home != target.name) {
            let Some(start) = self.model(home) else {
                continue;
            };
            let mut reached: Vec<&LayerModel> = vec![start];
            for entity in &entities {
                let next: Vec<&LayerModel> = self.joined(&reached, entity);
                if next.is_empty() {
                    return Some((
                        format!(
                            "names '{reference}', which metrics of model '{home}' can't read: {} {} no foreign key '{entity}'",
                            listed(&reached),
                            if reached.len() == 1 { "has" } else { "have" }
                        ),
                        Some(REACH_HELP.to_owned()),
                    ));
                }
                reached = next;
            }
            if !reached.iter().any(|model| model.name == target.name) {
                return Some((
                    format!(
                        "names '{reference}', whose entities lead from model '{home}' to {}, not to model '{}'",
                        listed(&reached),
                        target.name
                    ),
                    Some(REACH_HELP.to_owned()),
                ));
            }
        }
        None
    }
}
