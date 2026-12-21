//! The warehouse relation each semantic model reads.

use std::collections::HashMap;

use crate::manifest::_helpers::rows::ProjectRows;

/// Each model's and seed's qualified relation, then each source's `database.schema.table`, by name; a model's name wins over a source's.
pub(crate) fn semantic_relations(rows: &ProjectRows) -> HashMap<String, String> {
    let mut relations: HashMap<String, String> = HashMap::new();
    let destinations = rows
        .models
        .iter()
        .map(|model| (&model.name, &model.destination))
        .chain(
            rows.seeds
                .iter()
                .map(|seed| (&seed.name, &seed.destination)),
        );
    for (name, destination) in destinations {
        if let Some(relation) = &destination.qualified_name {
            relations.insert(name.clone(), relation.clone());
        }
    }
    for source in &rows.sources {
        let parts = [&source.database, &source.schema, &source.table];
        let relation: Vec<&str> = parts.iter().filter_map(|part| part.as_deref()).collect();
        if !relation.is_empty() {
            relations
                .entry(source.entry_name.clone())
                .or_insert_with(|| relation.join("."));
        }
    }
    relations
}
