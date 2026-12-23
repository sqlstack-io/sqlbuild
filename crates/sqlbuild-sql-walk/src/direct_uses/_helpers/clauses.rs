//! The columns each clause of a query level reads, query level by query level.

use std::collections::HashMap;

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::ExpressionWalk;
use sqlbabel_syntax::expressions::names::models::{Column, Identifier};
use sqlbabel_syntax::expressions::queries::models::{Ordered, Select, With};

use crate::direct_uses::_helpers::sources::{
    defined, derived_tables, name_key, names_relation, query_sources,
    resolved_name, with_ctes,
};
use crate::direct_uses::constants::{
    GROUP_BY, HAVING, JOIN_MATCH_CONDITION, JOIN_ON, JOIN_USING, ORDER_BY, QUALIFY, WHERE,
    WINDOW_ORDER_BY, WINDOW_PARTITION_BY,
};
use crate::direct_uses::models::{LevelColumn, QuerySource, UsageFact, UsageInput, VisibleCte};
use crate::query_levels::main::level_relations::level_relations;

/// Every direct use in `query` and the query levels inside it, CTEs included.
pub(crate) fn query_uses(
    query: &Expression,
    ctes: &[VisibleCte],
    input: UsageInput<'_>,
) -> Vec<UsageFact> {
    match query {
        Expression::Select(select) => select_uses(select, ctes, input),
        Expression::Union(union) => set_operation_uses(
            union.with.as_ref(),
            (&union.left, &union.right),
            ctes,
            input,
        ),
        Expression::Intersect(intersect) => set_operation_uses(
            intersect.with.as_ref(),
            (&intersect.left, &intersect.right),
            ctes,
            input,
        ),
        Expression::Except(except) => set_operation_uses(
            except.with.as_ref(),
            (&except.left, &except.right),
            ctes,
            input,
        ),
        Expression::Subquery(subquery) => query_uses(&subquery.this, ctes, input),
        Expression::Paren(paren) => query_uses(&paren.this, ctes, input),
        _ => Vec::new(),
    }
}

fn set_operation_uses(
    with: Option<&With>,
    (left, right): (&Expression, &Expression),
    outer: &[VisibleCte],
    input: UsageInput<'_>,
) -> Vec<UsageFact> {
    let ctes: Vec<VisibleCte> = with_ctes(defined(with), outer, input);
    let mut uses: Vec<UsageFact> = cte_uses(with, outer, input);
    uses.extend(query_uses(left, &ctes, input));
    uses.extend(query_uses(right, &ctes, input));
    uses
}

/// The CTE bodies of `with`, each against the CTEs defined before it, or all of them when recursive.
fn cte_uses(with: Option<&With>, outer: &[VisibleCte], input: UsageInput<'_>) -> Vec<UsageFact> {
    let Some(with) = with else {
        return Vec::new();
    };
    let mut uses: Vec<UsageFact> = Vec::new();
    for (position, cte) in with.ctes.iter().enumerate() {
        let before = if with.recursive {
            &with.ctes[..]
        } else {
            &with.ctes[..position]
        };
        let visible: Vec<VisibleCte> = with_ctes(before, outer, input);
        uses.extend(query_uses(&cte.this, &visible, input));
    }
    uses
}

fn select_uses(select: &Select, outer: &[VisibleCte], input: UsageInput<'_>) -> Vec<UsageFact> {
    let ctes: Vec<VisibleCte> = with_ctes(defined(select.with.as_ref()), outer, input);
    let sources: Vec<QuerySource> = query_sources(select, &ctes, input);
    let level = Level::new(&sources, input);
    let mut found: Vec<Reads<'_>> = Vec::new();
    for join in level_relations(select).joins {
        if let Some(on) = &join.on {
            found.push(level.clause(on, JOIN_ON));
        }
        if let Some(condition) = &join.match_condition {
            found.push(level.clause(condition, JOIN_MATCH_CONDITION));
        }
        for column in &join.using {
            found.push(Reads {
                uses: level.using(column),
                nested: Vec::new(),
            });
        }
    }
    let clauses = select
        .where_clause
        .iter()
        .map(|clause| (&clause.this, WHERE))
        .chain(groups(select).map(|expression| (expression, GROUP_BY)))
        .chain(select.having.iter().map(|clause| (&clause.this, HAVING)))
        .chain(select.qualify.iter().map(|clause| (&clause.this, QUALIFY)))
        .chain(orders(select).map(|ordered| (&ordered.this, ORDER_BY)));
    found.extend(clauses.map(|(expression, context)| level.clause(expression, context)));
    found.extend(select.expressions.iter().map(|item| level.windows(item)));
    let reads: Reads<'_> = Reads::merged(found);
    let mut uses: Vec<UsageFact> = reads.uses;
    uses.extend(cte_uses(select.with.as_ref(), outer, input));
    for query in reads.nested.into_iter().chain(derived_tables(select)) {
        uses.extend(query_uses(query, &ctes, input));
    }
    uses
}

fn groups(select: &Select) -> impl Iterator<Item = &Expression> {
    select
        .group_by
        .iter()
        .flat_map(|clause| &clause.expressions)
}

fn orders(select: &Select) -> impl Iterator<Item = &Ordered> {
    select
        .order_by
        .iter()
        .flat_map(|clause| &clause.expressions)
}

/// The uses a clause reads at its own query level, and the queries inside it that are levels of their own.
#[derive(Debug, Default)]
struct Reads<'a> {
    uses: Vec<UsageFact>,
    nested: Vec<&'a Expression>,
}

impl<'a> Reads<'a> {
    fn merged(parts: impl IntoIterator<Item = Reads<'a>>) -> Reads<'a> {
        let mut reads: Reads<'a> = Reads::default();
        for part in parts {
            reads.uses.extend(part.uses);
            reads.nested.extend(part.nested);
        }
        reads
    }
}

/// One query level: the relations its clauses' columns resolve against, their columns by name key.
#[derive(Debug)]
struct Level<'a> {
    sources: &'a [QuerySource],
    input: UsageInput<'a>,
    columns: HashMap<String, Vec<LevelColumn<'a>>>,
}

impl<'a> Level<'a> {
    fn new(sources: &'a [QuerySource], input: UsageInput<'a>) -> Self {
        let mut columns: HashMap<String, Vec<LevelColumn<'a>>> = HashMap::new();
        for (index, source) in sources.iter().enumerate() {
            for listed in source.columns.iter().flatten() {
                let resolved: String = input.profile.resolved_identifier(listed, false);
                columns
                    .entry(name_key(&resolved))
                    .or_default()
                    .push(LevelColumn {
                        source: index,
                        listed,
                        resolved,
                    });
            }
        }
        Level {
            sources,
            input,
            columns,
        }
    }

    /// The known columns at this level that `name` names, in source order.
    fn named(&self, name: &Identifier) -> impl Iterator<Item = &LevelColumn<'a>> {
        let resolved: String = resolved_name(self.input, name);
        self.columns
            .get(&name_key(&resolved))
            .into_iter()
            .flatten()
            .filter(move |column| {
                self.input
                    .profile
                    .same_identifier(&resolved, &column.resolved)
            })
    }

    /// The columns `expression` reads at this level, and the queries inside it.
    fn clause(&self, expression: &'a Expression, context: &'static str) -> Reads<'a> {
        if is_query(expression) {
            return Reads {
                uses: Vec::new(),
                nested: vec![expression],
            };
        }
        if let Expression::Column(column) = expression {
            return Reads {
                uses: self.column_use(column, context).into_iter().collect(),
                nested: Vec::new(),
            };
        }
        Reads::merged(
            expression
                .children()
                .into_iter()
                .map(|child| self.clause(child, context)),
        )
    }

    /// The window PARTITION BY and ORDER BY columns of a select-list item.
    fn windows(&self, expression: &'a Expression) -> Reads<'a> {
        if is_query(expression) {
            return Reads {
                uses: Vec::new(),
                nested: vec![expression],
            };
        }
        let mut parts: Vec<Reads<'a>> = Vec::new();
        if let Expression::WindowFunction(window) = expression {
            for partition in &window.over.partition_by {
                parts.push(self.clause(partition, WINDOW_PARTITION_BY));
            }
            for ordered in &window.over.order_by {
                parts.push(self.clause(&ordered.this, WINDOW_ORDER_BY));
            }
        }
        parts.extend(
            expression
                .children()
                .into_iter()
                .map(|child| self.windows(child)),
        );
        Reads::merged(parts)
    }

    /// A JOIN USING column, for every physical relation at this level that has it.
    fn using(&self, column: &Identifier) -> Vec<UsageFact> {
        let mut uses: Vec<UsageFact> = Vec::new();
        let mut reported: Option<usize> = None;
        for listed in self.named(column) {
            let Some(physical) = &self.sources[listed.source].physical else {
                continue;
            };
            if reported == Some(listed.source) {
                continue;
            }
            reported = Some(listed.source);
            uses.push(UsageFact {
                context: JOIN_USING,
                expression: column.name.clone(),
                source_name: physical.clone(),
                column: listed.listed.to_owned(),
                start: None,
                line: None,
                column_offset: None,
            });
        }
        uses
    }

    /// The physical relation's column `column` names, with its position.
    fn column_use(&self, column: &Column, context: &'static str) -> Option<UsageFact> {
        let (source, listed): (&QuerySource, &str) = match &column.table {
            Some(qualifier) => {
                let index: usize = self
                    .sources
                    .iter()
                    .position(|source| names_relation(self.input, qualifier, &source.alias))?;
                let listed: &str = self
                    .named(&column.name)
                    .find(|listed| listed.source == index)
                    .map_or(column.name.name.as_str(), |listed| listed.listed);
                (&self.sources[index], listed)
            }
            None => {
                let mut named = self.named(&column.name);
                let owner: &LevelColumn<'a> = named.next()?;
                if named.next().is_some() {
                    return None;
                }
                (&self.sources[owner.source], owner.listed)
            }
        };
        let physical: &String = source.physical.as_ref()?;
        let span = column.name.span.or(column.span);
        Some(UsageFact {
            context,
            expression: column.table.as_ref().map_or_else(
                || column.name.name.clone(),
                |qualifier| format!("{}.{}", qualifier.name, column.name.name),
            ),
            source_name: physical.clone(),
            column: listed.to_owned(),
            start: span.map(|span| span.start),
            line: span.map(|span| span.line),
            column_offset: span.map(|span| span.column),
        })
    }
}

fn is_query(expression: &Expression) -> bool {
    matches!(
        expression,
        Expression::Select(_)
            | Expression::Union(_)
            | Expression::Intersect(_)
            | Expression::Except(_)
            | Expression::Subquery(_)
    )
}
