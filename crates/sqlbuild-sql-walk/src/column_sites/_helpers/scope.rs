//! The relations, CTEs and select items one query level of a column-site walk reads.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::ExpressionWalk;
use sqlbabel_syntax::expressions::names::models::{Column, Identifier, TableRef};
use sqlbabel_syntax::expressions::operators::models::Alias;
use sqlbabel_syntax::expressions::queries::models::{Cte, JoinedTable, LateralView, Select, With};
use sqlbabel_syntax::tokens::models::Span;

use crate::column_sites::constants::STAR;
use crate::column_sites::models::{ProjectionSite, Source, SourceKind, Visible};
use crate::direct_uses::models::UsageInput;
use crate::query_levels::main::level_relations::level_relations;

/// Reads the sources of query levels, remembering the output columns of each CTE it reads.
#[derive(Debug)]
pub(crate) struct SourceReader<'a> {
    input: UsageInput<'a>,
    cte_outputs: RefCell<HashMap<*const Cte, Vec<String>>>,
}

impl<'a> SourceReader<'a> {
    pub(crate) fn new(input: UsageInput<'a>) -> Self {
        Self {
            input,
            cte_outputs: RefCell::new(HashMap::new()),
        }
    }

    /// The FROM and JOIN relations of `select` as sources, with the columns each one claims.
    pub(crate) fn level_sources(&self, select: &Select, visible: &Visible<'_>) -> Vec<Source> {
        level_relations(select)
            .relations
            .into_iter()
            .filter_map(|relation| self.relation_source(relation, visible))
            .chain(select.lateral_views.iter().map(lateral_view_source))
            .collect()
    }

    fn relation_source(&self, relation: &Expression, visible: &Visible<'_>) -> Option<Source> {
        match relation {
            Expression::Table(table) => Some(self.table_source(table, visible)),
            Expression::Subquery(subquery) => Some(Source {
                alias: subquery
                    .alias
                    .as_ref()
                    .map(|alias| alias.name.clone())
                    .unwrap_or_default(),
                kind: SourceKind::Other,
                columns: renamed_or(&subquery.column_aliases, || {
                    self.query_outputs(&subquery.this, visible)
                }),
            }),
            Expression::Alias(alias) => {
                let (kind, claimed): (SourceKind, Vec<String>) =
                    match self.relation_source(&alias.this, visible) {
                        Some(inner) => (inner.kind, inner.columns),
                        None => (SourceKind::Other, opaque_columns(alias)?),
                    };
                Some(Source {
                    alias: alias.alias.name.clone(),
                    kind,
                    columns: renamed_or(&alias.column_aliases, || claimed),
                })
            }
            Expression::Values(values) => Some(Source {
                alias: values
                    .alias
                    .as_ref()
                    .map(|alias| alias.name.clone())
                    .unwrap_or_default(),
                kind: SourceKind::Other,
                columns: lowered(values.column_aliases.iter().map(|name| &name.name)),
            }),
            Expression::JoinedTable(group) => Some(self.group_source(group, visible)),
            Expression::Paren(paren) => self.relation_source(&paren.this, visible),
            _ => None,
        }
    }

    /// An aliased join group as one source over the members the walk can read.
    fn group_source(&self, group: &JoinedTable, visible: &Visible<'_>) -> Source {
        let members: Vec<Source> = std::iter::once(&group.left)
            .chain(group.joins.iter().map(|join| &join.this))
            .filter_map(|member| self.relation_source(member, visible))
            .chain(group.lateral_views.iter().map(lateral_view_source))
            .collect();
        Source {
            alias: group
                .alias
                .as_ref()
                .map(|alias| alias.name.clone())
                .unwrap_or_default(),
            columns: members
                .iter()
                .flat_map(|member| member.columns.iter().cloned())
                .collect(),
            kind: SourceKind::Group(members),
        }
    }

    fn table_source(&self, table: &TableRef, visible: &Visible<'_>) -> Source {
        let alias: &Identifier = table.alias.as_ref().unwrap_or(&table.name);
        let cte: Option<usize> = if table.schema.is_none() {
            visible
                .ctes
                .iter()
                .rposition(|cte| self.names_cte(&table.name, cte))
        } else {
            None
        };
        let (kind, claimed): (SourceKind, Vec<String>) = match cte {
            Some(index) => (
                SourceKind::Cte(table.name.name.to_lowercase()),
                self.cte_columns(visible, index),
            ),
            None => (
                SourceKind::Table {
                    name: table.name.name.to_lowercase(),
                    qualified: table.schema.is_some(),
                },
                self.listed_columns(&table.name.name),
            ),
        };
        Source {
            alias: alias.name.clone(),
            kind,
            columns: renamed_or(&table.column_aliases, || claimed),
        }
    }

    /// Whether `name` as written names `cte`, compared as the dialect resolves names.
    fn names_cte(&self, name: &Identifier, cte: &Cte) -> bool {
        let profile = self.input.profile;
        profile.same_identifier(
            &profile.resolved_identifier(&name.name, name.quoted),
            &profile.resolved_identifier(&cte.alias.name, cte.alias.quoted),
        )
    }

    /// The columns of the CTE at `index` among the visible ones, read once and against the CTEs before it.
    fn cte_columns(&self, visible: &Visible<'_>, index: usize) -> Vec<String> {
        let cte: &Cte = visible.ctes[index];
        if !cte.columns.is_empty() {
            return lowered(cte.columns.iter().map(|name| &name.name));
        }
        let key: *const Cte = std::ptr::from_ref(cte);
        if let Some(columns) = self.cte_outputs.borrow().get(&key) {
            return columns.clone();
        }
        self.cte_outputs.borrow_mut().insert(key, Vec::new());
        let before = Visible {
            ctes: visible.ctes[..index].to_vec(),
        };
        let columns: Vec<String> = self.query_outputs(&cte.this, &before);
        self.cte_outputs.borrow_mut().insert(key, columns.clone());
        columns
    }

    fn listed_columns(&self, name: &str) -> Vec<String> {
        self.input
            .tables
            .iter()
            .find(|listed| listed.name.eq_ignore_ascii_case(name))
            .map(|listed| lowered(listed.columns.iter()))
            .unwrap_or_default()
    }

    /// The output names of `query`'s first branch, stars read from its sources, unnamed items left out.
    fn query_outputs(&self, query: &Expression, visible: &Visible<'_>) -> Vec<String> {
        let outer: Visible<'_> = extended(visible, query_with(query), None);
        let Some(select) = first_branch_select(query) else {
            return Vec::new();
        };
        let inner: Visible<'_> = extended(&outer, select.with.as_ref(), None);
        let mut sources: Option<Vec<Source>> = None;
        let mut columns: Vec<String> = Vec::new();
        for item in &select.expressions {
            if let Some(qualifier) = star_table(item) {
                let level: &[Source] =
                    sources.get_or_insert_with(|| self.level_sources(select, &inner));
                columns.extend(star_columns(level, qualifier.as_deref()));
            } else if let Some(name) = output_name(item) {
                columns.push(name.name.to_lowercase());
            }
        }
        columns
    }
}

/// The columns a star over `level` passes on: every source's, or the one `qualifier` names.
fn star_columns(level: &[Source], qualifier: Option<&str>) -> Vec<String> {
    let mut columns: Vec<String> = Vec::new();
    for source in level {
        if qualifier.is_none_or(|qualifier| source.alias.to_lowercase() == qualifier) {
            columns.extend(source.columns.iter().cloned());
        }
    }
    columns
}

/// The columns an aliased relation the walk cannot read claims: its alias list, or a function's alias as its one value column; unknown for anything else.
fn opaque_columns(alias: &Alias) -> Option<Vec<String>> {
    match alias.column_aliases.is_empty() {
        false => Some(Vec::new()),
        true => Some(vec![alias.alias.name.to_lowercase()]),
    }
}

/// A Hive-style LATERAL VIEW as a source claiming the columns it lists.
fn lateral_view_source(view: &LateralView) -> Source {
    Source {
        alias: view
            .table_alias
            .as_ref()
            .map(|alias| alias.name.clone())
            .unwrap_or_default(),
        kind: SourceKind::Other,
        columns: lowered(view.column_aliases.iter().map(|name| &name.name)),
    }
}

fn renamed_or(renamed: &[Identifier], claimed: impl FnOnce() -> Vec<String>) -> Vec<String> {
    if renamed.is_empty() {
        claimed()
    } else {
        lowered(renamed.iter().map(|name| &name.name))
    }
}

/// The WITH clause of a query, when it has one.
pub(crate) fn query_with(query: &Expression) -> Option<&With> {
    match query {
        Expression::Select(select) => select.with.as_ref(),
        Expression::Union(union) => union.with.as_ref(),
        Expression::Intersect(intersect) => intersect.with.as_ref(),
        Expression::Except(except) => except.with.as_ref(),
        _ => None,
    }
}

/// Whether `expression` is a query of its own: a select, a set operation or a subquery.
pub(crate) fn is_query(expression: &Expression) -> bool {
    matches!(
        expression,
        Expression::Select(_)
            | Expression::Union(_)
            | Expression::Intersect(_)
            | Expression::Except(_)
            | Expression::Subquery(_)
    )
}

/// Every CTE `statements` define, at any depth, once each.
pub(crate) fn all_ctes(statements: &[Expression]) -> Vec<&Cte> {
    let mut ctes: Vec<&Cte> = Vec::new();
    let mut seen: HashSet<*const Cte> = HashSet::new();
    let mut pending: Vec<&Expression> = statements.iter().collect();
    while let Some(query) = pending.pop() {
        for node in query.dfs() {
            for cte in defined_ctes(node) {
                if seen.insert(std::ptr::from_ref(cte)) {
                    ctes.push(cte);
                    pending.push(&cte.this);
                }
            }
        }
    }
    ctes
}

fn defined_ctes(query: &Expression) -> &[Cte] {
    query_with(query).map_or(&[], |with| with.ctes.as_slice())
}

/// `visible` and then the CTEs of `with` a body at `position` can read, or all of them when recursive.
pub(crate) fn extended<'a>(
    visible: &Visible<'a>,
    with: Option<&'a With>,
    position: Option<usize>,
) -> Visible<'a> {
    let Some(with) = with else {
        return visible.clone();
    };
    let defined: &'a [Cte] = match position {
        Some(position) if !with.recursive => &with.ctes[..position],
        _ => &with.ctes,
    };
    let mut ctes: Vec<&'a Cte> = visible.ctes.clone();
    ctes.extend(defined.iter());
    Visible { ctes }
}

fn output_name(item: &Expression) -> Option<&Identifier> {
    match item {
        Expression::Alias(alias) => Some(&alias.alias),
        Expression::Column(column) if column.name.name != STAR => Some(&column.name),
        _ => None,
    }
}

fn lowered<'s>(names: impl Iterator<Item = &'s String>) -> Vec<String> {
    names.map(|name| name.to_lowercase()).collect()
}

/// The select that names a query's output columns: the first branch of a set operation.
pub(crate) fn first_branch_select(body: &Expression) -> Option<&Select> {
    match body {
        Expression::Select(select) => Some(select),
        Expression::Union(union) => first_branch_select(&union.left),
        Expression::Intersect(intersect) => first_branch_select(&intersect.left),
        Expression::Except(except) => first_branch_select(&except.left),
        Expression::Subquery(subquery) => first_branch_select(&subquery.this),
        Expression::Paren(paren) => first_branch_select(&paren.this),
        _ => None,
    }
}

/// CTEs whose output passes the target column through a star become targets themselves.
pub(crate) fn star_derived_ctes(
    ctes: &[&Cte],
    target_tables: &HashSet<String>,
    seed: HashSet<String>,
) -> HashSet<String> {
    let mut derived: HashSet<String> = seed;
    loop {
        let before: usize = derived.len();
        for cte in ctes {
            let name: String = cte.alias.name.to_lowercase();
            if !derived.contains(&name)
                && first_branch_select(&cte.this)
                    .is_some_and(|select| stars_over_targets(select, target_tables, &derived))
            {
                derived.insert(name);
            }
        }
        if derived.len() == before {
            return derived;
        }
    }
}

fn stars_over_targets(
    select: &Select,
    target_tables: &HashSet<String>,
    target_ctes: &HashSet<String>,
) -> bool {
    let relations: HashMap<String, String> = select_relation_names(select);
    let target = |name: &String| target_tables.contains(name) || target_ctes.contains(name);
    select
        .expressions
        .iter()
        .any(|item| match star_table(item) {
            Some(None) => relations.values().any(target),
            Some(Some(qualifier)) => relations.get(&qualifier).is_some_and(target),
            None => false,
        })
}

/// Each visible name of a select's table relations, lowercased, mapped to its lowercased table name.
fn select_relation_names(select: &Select) -> HashMap<String, String> {
    let mut names: HashMap<String, String> = HashMap::new();
    for relation in level_relations(select).relations {
        if let Expression::Table(table) = relation {
            let name: String = table.name.name.to_lowercase();
            let visible: String = table
                .alias
                .as_ref()
                .map_or_else(|| name.clone(), |alias| alias.name.to_lowercase());
            names.insert(visible, name);
        }
    }
    names
}

/// `Some(None)` for `*`, `Some(Some(qualifier))` for `t.*`, `None` otherwise.
pub(crate) fn star_table(item: &Expression) -> Option<Option<String>> {
    match item {
        Expression::Star(star) => Some(star.table.as_ref().map(|table| table.name.to_lowercase())),
        Expression::Column(column) if column.name.name == STAR => {
            Some(column.table.as_ref().map(|table| table.name.to_lowercase()))
        }
        _ => None,
    }
}

/// The span of a star select item.
pub(crate) fn star_span(item: &Expression) -> Option<Span> {
    match item {
        Expression::Star(star) => star.span.0,
        Expression::Column(column) => column.span,
        _ => None,
    }
}

/// The source range of a column reference, from its qualifier to the end of its name.
pub(crate) fn column_range(column: &Column) -> Option<(usize, usize)> {
    let name: Span = column.name.span.or(column.span)?;
    let start: usize = column
        .table
        .as_ref()
        .and_then(|table| table.span)
        .or(column.span)
        .map_or(name.start, |span| span.start.min(name.start));
    Some((start, name.end))
}

/// The query a FROM or JOIN relation reads as a derived table, without correlation.
pub(crate) fn derived_query(relation: &Expression) -> Option<&Expression> {
    match relation {
        Expression::Subquery(subquery) if !subquery.lateral => Some(&subquery.this),
        Expression::Alias(alias) => derived_query(&alias.this),
        Expression::Paren(paren) => derived_query(&paren.this),
        _ => None,
    }
}

/// The select item a column reference starting at `start` is, with its alias.
pub(crate) fn projection_site(select: &Select, start: usize) -> Option<ProjectionSite> {
    for item in &select.expressions {
        match item {
            Expression::Alias(alias) if starts_at(&alias.this, start) => {
                return Some(ProjectionSite {
                    alias: Some(alias.alias.name.clone()),
                    alias_start: alias.alias.span.map(|span| span.start),
                    alias_end: alias.alias.span.map(|span| span.end),
                });
            }
            item if starts_at(item, start) => {
                return Some(ProjectionSite {
                    alias: None,
                    alias_start: None,
                    alias_end: None,
                });
            }
            _ => {}
        }
    }
    None
}

fn starts_at(expression: &Expression, start: usize) -> bool {
    match expression {
        Expression::Column(column) => {
            column_range(column).map(|(column_start, _)| column_start) == Some(start)
        }
        _ => false,
    }
}
