//! The columns each clause of a query level reads, query level by query level.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::ExpressionWalk;
use sqlbabel_syntax::expressions::names::models::{Column, Identifier};
use sqlbabel_syntax::expressions::queries::models::{Select, With};

use crate::semantic_usage::_helpers::sources::{
    defined, derived_tables, names_match, query_sources, with_ctes,
};
use crate::semantic_usage::constants::{
    GROUP_BY, HAVING, JOIN_MATCH_CONDITION, JOIN_ON, JOIN_USING, ORDER_BY, QUALIFY, WHERE,
    WINDOW_ORDER_BY, WINDOW_PARTITION_BY,
};
use crate::semantic_usage::models::{QuerySource, UsageFact, UsageInput, VisibleCte};

/// Every direct use in `query` and the query levels inside it, CTEs included.
pub(crate) fn query_uses(
    query: &Expression,
    ctes: &[VisibleCte],
    input: UsageInput<'_>,
    uses: &mut Vec<UsageFact>,
) {
    match query {
        Expression::Select(select) => select_uses(select, ctes, input, uses),
        Expression::Union(union) => set_operation_uses(
            union.with.as_ref(),
            (&union.left, &union.right),
            ctes,
            input,
            uses,
        ),
        Expression::Intersect(intersect) => set_operation_uses(
            intersect.with.as_ref(),
            (&intersect.left, &intersect.right),
            ctes,
            input,
            uses,
        ),
        Expression::Except(except) => set_operation_uses(
            except.with.as_ref(),
            (&except.left, &except.right),
            ctes,
            input,
            uses,
        ),
        Expression::Subquery(subquery) => query_uses(&subquery.this, ctes, input, uses),
        Expression::Paren(paren) => query_uses(&paren.this, ctes, input, uses),
        _ => {}
    }
}

fn set_operation_uses(
    with: Option<&With>,
    (left, right): (&Expression, &Expression),
    outer: &[VisibleCte],
    input: UsageInput<'_>,
    uses: &mut Vec<UsageFact>,
) {
    let ctes: Vec<VisibleCte> = with_ctes(defined(with), outer, input);
    cte_uses(with, outer, input, uses);
    query_uses(left, &ctes, input, uses);
    query_uses(right, &ctes, input, uses);
}

/// The CTE bodies of `with`, each against the CTEs defined before it, or all of them when recursive.
fn cte_uses(
    with: Option<&With>,
    outer: &[VisibleCte],
    input: UsageInput<'_>,
    uses: &mut Vec<UsageFact>,
) {
    let Some(with) = with else {
        return;
    };
    for (position, cte) in with.ctes.iter().enumerate() {
        let before = if with.recursive {
            &with.ctes[..]
        } else {
            &with.ctes[..position]
        };
        let visible: Vec<VisibleCte> = with_ctes(before, outer, input);
        query_uses(&cte.this, &visible, input, uses);
    }
}

fn select_uses(
    select: &Select,
    outer: &[VisibleCte],
    input: UsageInput<'_>,
    uses: &mut Vec<UsageFact>,
) {
    let ctes: Vec<VisibleCte> = with_ctes(defined(select.with.as_ref()), outer, input);
    let sources: Vec<QuerySource> = query_sources(select, &ctes, input);
    let level = Level {
        sources: &sources,
        input,
    };
    let mut nested: Vec<&Expression> = Vec::new();
    for join in &select.joins {
        if let Some(on) = &join.on {
            level.clause(on, JOIN_ON, uses, &mut nested);
        }
        if let Some(condition) = &join.match_condition {
            level.clause(condition, JOIN_MATCH_CONDITION, uses, &mut nested);
        }
        for column in &join.using {
            level.using(column, uses);
        }
    }
    if let Some(clause) = &select.where_clause {
        level.clause(&clause.this, WHERE, uses, &mut nested);
    }
    for expression in select
        .group_by
        .iter()
        .flat_map(|clause| &clause.expressions)
    {
        level.clause(expression, GROUP_BY, uses, &mut nested);
    }
    if let Some(clause) = &select.having {
        level.clause(&clause.this, HAVING, uses, &mut nested);
    }
    if let Some(clause) = &select.qualify {
        level.clause(&clause.this, QUALIFY, uses, &mut nested);
    }
    for ordered in select
        .order_by
        .iter()
        .flat_map(|clause| &clause.expressions)
    {
        level.clause(&ordered.this, ORDER_BY, uses, &mut nested);
    }
    for item in &select.expressions {
        level.windows(item, uses, &mut nested);
    }
    cte_uses(select.with.as_ref(), outer, input, uses);
    for query in nested {
        query_uses(query, &ctes, input, uses);
    }
    for query in derived_tables(select) {
        query_uses(query, &ctes, input, uses);
    }
}

/// One query level: the relations its clauses' columns resolve against.
struct Level<'a> {
    sources: &'a [QuerySource],
    input: UsageInput<'a>,
}

impl<'a> Level<'a> {
    /// The columns `expression` reads at this level; the queries inside it go to `nested`.
    fn clause(
        &self,
        expression: &'a Expression,
        context: &'static str,
        uses: &mut Vec<UsageFact>,
        nested: &mut Vec<&'a Expression>,
    ) {
        if is_query(expression) {
            nested.push(expression);
            return;
        }
        if let Expression::Column(column) = expression {
            if let Some(fact) = self.column_use(column, context) {
                uses.push(fact);
            }
            return;
        }
        for child in expression.children() {
            self.clause(child, context, uses, nested);
        }
    }

    /// The window PARTITION BY and ORDER BY columns of a select-list item.
    fn windows(
        &self,
        expression: &'a Expression,
        uses: &mut Vec<UsageFact>,
        nested: &mut Vec<&'a Expression>,
    ) {
        if is_query(expression) {
            nested.push(expression);
            return;
        }
        if let Expression::WindowFunction(window) = expression {
            for partition in &window.over.partition_by {
                self.clause(partition, WINDOW_PARTITION_BY, uses, nested);
            }
            for ordered in &window.over.order_by {
                self.clause(&ordered.this, WINDOW_ORDER_BY, uses, nested);
            }
        }
        for child in expression.children() {
            self.windows(child, uses, nested);
        }
    }

    /// A JOIN USING column, for every physical relation at this level that has it.
    fn using(&self, column: &Identifier, uses: &mut Vec<UsageFact>) {
        for source in self.sources {
            let (Some(physical), Some(columns)) = (&source.physical, &source.columns) else {
                continue;
            };
            if let Some(listed) = columns
                .iter()
                .find(|listed| names_match(self.input, column, listed))
            {
                uses.push(UsageFact {
                    context: JOIN_USING,
                    expression: column.name.clone(),
                    source_name: physical.clone(),
                    column: listed.clone(),
                    start: None,
                    line: None,
                    column_offset: None,
                });
            }
        }
    }

    /// The physical relation's column `column` names, with its position.
    fn column_use(&self, column: &Column, context: &'static str) -> Option<UsageFact> {
        let source: &QuerySource = match &column.table {
            Some(qualifier) => self
                .sources
                .iter()
                .find(|source| names_match(self.input, qualifier, &source.alias))?,
            None => {
                let matches = |source: &&QuerySource| -> usize {
                    source.columns.as_ref().map_or(0, |columns| {
                        columns
                            .iter()
                            .filter(|listed| names_match(self.input, &column.name, listed))
                            .count()
                    })
                };
                let mut owners = self.sources.iter().filter(|source| matches(source) > 0);
                let owner: &QuerySource = owners.next()?;
                if owners.next().is_some() || matches(&owner) > 1 {
                    return None;
                }
                owner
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
            column: column.name.name.clone(),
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
