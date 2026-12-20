//! Whether a dimension reference such as `dim_users__country` reaches a dimension through the entities it names.

use sqlbuild_model_config::semantic_layer::models::{EntityKind, SemanticEntity};

use crate::semantic_layer::_helpers::metrics::Unresolved;
use crate::semantic_layer::constants::{
    DIMENSION_HELP, GRAINED_PATH_PARTS, GRAINS, METRIC_TIME, PATH_SEPARATOR, YEAR_GRAIN,
};
use crate::semantic_layer::models::LayerModel;

/// Whether `word` names a grain a time dimension is read at.
pub(crate) fn is_grain(word: &str) -> bool {
    GRAINS.contains(&word) || word == YEAR_GRAIN
}

/// The model a foreign entity's target call names, such as `dim_users` for `__ref("marts.dim_users")`.
pub(crate) fn target_model(entity: &SemanticEntity) -> Option<String> {
    let (call, _) = entity.target.as_ref()?;
    let quoted: &str = call.rsplit('"').nth(1)?;
    Some(quoted.rsplit('.').next().unwrap_or(quoted).to_owned())
}

/// The semantic models of a project, by the entities that reach them.
pub(crate) struct DimensionNames<'a> {
    pub(crate) models: &'a [LayerModel],
}

/// Whether `model` declares an entity called `name` of its own.
pub(crate) fn owns_entity(model: &LayerModel, name: &str) -> bool {
    let own = |entity: &SemanticEntity| entity.name == name && entity.kind != EntityKind::Foreign;
    model.semantics.model.entities.iter().any(own)
}

/// Whether `model` declares an entity called `name`, its own or a foreign one.
fn declares_entity(model: &LayerModel, name: &str) -> bool {
    let named = |entity: &SemanticEntity| entity.name == name;
    model.semantics.model.entities.iter().any(named)
}

/// Whether `model` declares `dimension`, or reads its default time dimension from that column.
pub(crate) fn declares_dimension(model: &LayerModel, dimension: &str) -> bool {
    let semantics = &model.semantics.model;
    let time: bool = semantics
        .default_time_dimension
        .as_ref()
        .is_some_and(|time| time.column == dimension);
    time || semantics
        .dimensions
        .iter()
        .map(|declared| declared.name.as_str())
        .any(|name| name == dimension)
}

impl<'a> DimensionNames<'a> {
    /// The model named `name`.
    pub(crate) fn model(&self, name: &str) -> Option<&'a LayerModel> {
        self.models.iter().find(|model| model.name == name)
    }

    /// The models whose own entity is called `name`.
    fn owning(&self, name: &str) -> Vec<&'a LayerModel> {
        self.models
            .iter()
            .filter(|model| owns_entity(model, name))
            .collect()
    }

    /// The models `entity` of some model leads to: itself when it is the model's own, otherwise its target.
    fn through(&self, model: &'a LayerModel, entity: &SemanticEntity) -> Vec<&'a LayerModel> {
        if entity.kind != EntityKind::Foreign {
            return vec![model];
        }
        let mut reached: Vec<&'a LayerModel> = self.owning(&entity.name);
        reached.extend(target_model(entity).and_then(|name| self.model(&name)));
        reached
    }

    /// The models an entity called `name` leads to from any of `from`, or from any model when `from` is `None`.
    fn reached(&self, from: Option<&[&'a LayerModel]>, name: &str) -> Vec<&'a LayerModel> {
        let sources: Vec<&'a LayerModel> = match from {
            Some(from) => from.to_vec(),
            None => self.models.iter().collect(),
        };
        let mut reached: Vec<&'a LayerModel> = Vec::new();
        for model in sources {
            for entity in &model.semantics.model.entities {
                if entity.name == name {
                    reached.extend(self.through(model, entity));
                }
            }
        }
        reached
    }

    /// Why the entity path `parts` of `reference`, ending in its dimension, reaches no dimension.
    fn path_problem(&self, reference: &str, parts: &[&str]) -> Option<Unresolved> {
        let (dimension, entities) = parts.split_last()?;
        let mut reached: Option<Vec<&'a LayerModel>> = None;
        for entity in entities {
            let next: Vec<&'a LayerModel> = self.reached(reached.as_deref(), entity);
            if next.is_empty() {
                return Some((
                    format!(
                        "names '{reference}', whose entity '{entity}' no semantic model reaches"
                    ),
                    Some(DIMENSION_HELP.to_owned()),
                ));
            }
            reached = Some(next);
        }
        let found: bool = reached
            .unwrap_or_default()
            .iter()
            .any(|model| declares_dimension(model, dimension));
        (!found).then(|| {
            (
                format!(
                    "names '{reference}', but the model entity '{}' reaches declares no dimension '{dimension}'",
                    entities.last().copied().unwrap_or_default()
                ),
                Some(DIMENSION_HELP.to_owned()),
            )
        })
    }

    /// Why `reference` reaches no dimension or entity, and how to fix it.
    pub(crate) fn unresolved(&self, reference: &str) -> Option<Unresolved> {
        let parts: Vec<&str> = reference.split(PATH_SEPARATOR).collect();
        if parts.first() == Some(&METRIC_TIME) {
            return match parts.as_slice() {
                [_] => None,
                [_, grain] if is_grain(grain) => None,
                _ => Some((
                    format!("names '{reference}', which is no grain of metric_time"),
                    Some(DIMENSION_HELP.to_owned()),
                )),
            };
        }
        if let [entity] = parts.as_slice() {
            let declared: bool = self
                .models
                .iter()
                .any(|model| declares_entity(model, entity));
            return (!declared).then(|| {
                (
                    format!("names '{reference}', which is no entity and has no entity it is read through"),
                    Some(DIMENSION_HELP.to_owned()),
                )
            });
        }
        let whole: Option<Unresolved> = self.path_problem(reference, &parts);
        let grained: bool =
            parts.len() >= GRAINED_PATH_PARTS && parts.last().is_some_and(|last| is_grain(last));
        if whole.is_none() || !grained {
            return whole;
        }
        self.path_problem(reference, &parts[..parts.len() - 1])
    }
}
