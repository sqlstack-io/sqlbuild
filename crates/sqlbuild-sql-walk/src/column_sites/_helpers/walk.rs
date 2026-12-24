//! The column-site walk: query level by query level, each reference resolved against its scope chain.

use std::collections::HashSet;

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;
use sqlbabel_syntax::ExpressionWalk;
use sqlbabel_syntax::expressions::names::models::Column;
use sqlbabel_syntax::expressions::queries::models::{JoinKind, Select, With};

use crate::column_sites::_helpers::scope::{
    SourceReader, all_ctes, column_range, extended, is_query, projection_site, star_derived_ctes,
    star_span, star_table,
};
use crate::column_sites::constants::{
    CTE_SCOPE_PREFIX, DERIVED_SCOPE, ROOT_SCOPE, STAR, SUBQUERY_SCOPE,
};
use crate::column_sites::models::{
    ColumnSites, ColumnTarget, OutputSite, QueryScope, ReferenceSite, Resolution, ScopedSpan,
    Source, SourceKind, Visible,
};
use crate::direct_uses::models::UsageInput;
use crate::query_levels::main::derived_subquery::derived_subquery;
use crate::query_levels::main::level_relations::level_relations;

/// One walk over parsed statements, collecting the sites that use the target column.
#[derive(Debug)]
pub(crate) struct ColumnWalk<'a> {
    statements: &'a [Expression],
    target: &'a ColumnTarget<'a>,
    reader: SourceReader<'a>,
    target_ctes: HashSet<String>,
    sites: ColumnSites,
    seen: HashSet<(usize, usize)>,
}

/// The nodes one query level reads itself, the subqueries inside them, and its derived tables.
#[derive(Debug)]
struct LevelNodes<'a> {
    nodes: Vec<&'a Expression>,
    subqueries: Vec<&'a Expression>,
    derived: Vec<&'a Expression>,
}

impl<'a> ColumnWalk<'a> {
    pub(crate) fn new(
        statements: &'a [Expression],
        target: &'a ColumnTarget<'a>,
        profile: &'static dyn DialectProfile,
    ) -> Self {
        Self {
            statements,
            target,
            reader: SourceReader::new(UsageInput {
                tables: target.tables,
                profile,
            }),
            target_ctes: star_derived_ctes(
                &all_ctes(statements),
                &target.target_tables,
                target.target_ctes.clone(),
            ),
            sites: ColumnSites::default(),
            seen: HashSet::new(),
        }
    }

    /// Every site of every statement.
    pub(crate) fn sites(mut self) -> ColumnSites {
        let visible: Visible<'a> = Visible::default();
        for statement in self.statements {
            let scope = QueryScope {
                role: ROOT_SCOPE,
                visible: &visible,
                outer: &[],
                later: false,
            };
            self.query(statement, scope);
        }
        self.sites
    }

    fn query(&mut self, query: &'a Expression, scope: QueryScope<'_, 'a>) {
        match query {
            Expression::Select(select) => self.select(query, select, scope),
            Expression::Union(union) => self.branches(query, (&union.left, &union.right), scope),
            Expression::Intersect(intersect) => {
                self.branches(query, (&intersect.left, &intersect.right), scope);
            }
            Expression::Except(except) => {
                self.branches(query, (&except.left, &except.right), scope);
            }
            Expression::Subquery(subquery) => self.query(&subquery.this, scope),
            Expression::Paren(paren) => self.query(&paren.this, scope),
            _ => {}
        }
    }

    /// The CTEs of a set operation, then its branches; only the first branch names the outputs.
    fn branches(
        &mut self,
        query: &'a Expression,
        (left, right): (&'a Expression, &'a Expression),
        scope: QueryScope<'_, 'a>,
    ) {
        let with: Option<&'a With> = query.with_clause();
        self.ctes(with, scope.visible);
        let inner: Visible<'a> = extended(scope.visible, with, None);
        self.query(
            left,
            QueryScope {
                visible: &inner,
                ..scope
            },
        );
        self.query(
            right,
            QueryScope {
                visible: &inner,
                later: true,
                ..scope
            },
        );
    }

    fn ctes(&mut self, with: Option<&'a With>, visible: &Visible<'a>) {
        let Some(with) = with else {
            return;
        };
        for (position, cte) in with.ctes.iter().enumerate() {
            let before: Visible<'a> = extended(visible, Some(with), Some(position));
            let role: String = format!("{CTE_SCOPE_PREFIX}{}", cte.alias.name);
            let scope = QueryScope {
                role: &role,
                visible: &before,
                outer: &[],
                later: false,
            };
            self.query(&cte.this, scope);
        }
    }

    fn select(&mut self, query: &'a Expression, select: &'a Select, scope: QueryScope<'_, 'a>) {
        let inner: Visible<'a> = extended(scope.visible, select.with.as_ref(), None);
        let sources: Vec<Source> = self.reader.level_sources(select, &inner);
        let mut chain: Vec<&[Source]> = vec![&sources];
        chain.extend(scope.outer.iter().copied());
        self.record_outputs(select, scope.role);
        if !scope.later {
            self.record_stars(select, &sources, scope.role);
        }
        self.record_joins(select, &sources, scope.role);
        let level: LevelNodes<'a> = level_nodes(query, select);
        let shadowed: HashSet<(usize, usize)> = self.lambda_uses(&level.nodes);
        let reading = QueryScope {
            outer: &chain,
            ..scope
        };
        for node in &level.nodes {
            if let Expression::Column(column) = node
                && self.names_target(column)
                && !(column.table.is_none()
                    && column_range(column).is_some_and(|range| shadowed.contains(&range)))
            {
                self.record_column(column, select, reading);
            }
        }
        self.ctes(select.with.as_ref(), scope.visible);
        for derived in level.derived {
            let derived_scope = QueryScope {
                role: DERIVED_SCOPE,
                visible: &inner,
                outer: &[],
                later: false,
            };
            self.query(derived, derived_scope);
        }
        for subquery in level.subqueries {
            let correlated = QueryScope {
                role: SUBQUERY_SCOPE,
                visible: &inner,
                outer: &chain,
                later: false,
            };
            self.query(subquery, correlated);
        }
    }

    fn names_target(&self, column: &Column) -> bool {
        column.name.name != STAR && column.name.name.to_lowercase() == self.target.column
    }

    /// Spans of unqualified uses of a lambda parameter named like the column, which read the parameter.
    fn lambda_uses(&self, nodes: &[&Expression]) -> HashSet<(usize, usize)> {
        let mut shadowed: HashSet<(usize, usize)> = HashSet::new();
        for node in nodes {
            let Expression::Lambda(lambda) = node else {
                continue;
            };
            if !lambda
                .parameters
                .iter()
                .any(|parameter| parameter.name.to_lowercase() == self.target.column)
            {
                continue;
            }
            for inner in lambda.body.dfs() {
                if let Expression::Column(column) = inner
                    && column.table.is_none()
                    && self.names_target(column)
                    && let Some(range) = column_range(column)
                {
                    shadowed.insert(range);
                }
            }
        }
        shadowed
    }

    /// One reference to the column; `scope.outer` is the whole chain it resolves in, innermost first.
    fn record_column(&mut self, column: &Column, select: &Select, scope: QueryScope<'_, 'a>) {
        let (Some((start, end)), Some(name_span)) = (column_range(column), column.name.span) else {
            return;
        };
        if !self.seen.insert((start, end)) {
            return;
        }
        match self.resolve(column, scope.outer) {
            Resolution::Target => self.sites.references.push(ReferenceSite {
                start,
                end,
                name_start: name_span.start,
                name_end: name_span.end,
                scope: scope.role.to_owned(),
                projection: if scope.later {
                    None
                } else {
                    projection_site(select, start)
                },
            }),
            Resolution::Other => {}
            Resolution::Unknown => {
                if scope.outer.iter().any(|level| self.has_target(level)) {
                    self.sites.unresolved.push(ScopedSpan {
                        start: Some(start),
                        end: Some(end),
                        scope: scope.role.to_owned(),
                    });
                }
            }
        }
    }

    /// A qualified reference by its relation, an unqualified one by the only source that claims it.
    fn resolve(&self, column: &Column, chain: &[&[Source]]) -> Resolution {
        if let Some(qualifier) = &column.table {
            return source_named(chain, &qualifier.name.to_lowercase())
                .map_or(Resolution::Unknown, |source| {
                    self.classify(source, &column.name.name.to_lowercase())
                });
        }
        let name: String = column.name.name.to_lowercase();
        for level in chain {
            if let Some(resolution) = self.level_resolution(level, &name) {
                return resolution;
            }
        }
        Resolution::Unknown
    }

    /// How `name` resolves at one level: its only claimant, ambiguous, or not here.
    fn level_resolution(&self, level: &[Source], name: &str) -> Option<Resolution> {
        let mut owner: Option<&Source> = None;
        let mut owners: usize = 0;
        let mut claims: usize = 0;
        for source in level {
            let count: usize = claim_count(source, name);
            if count > 0 {
                owner = Some(source);
                owners += 1;
                claims += count;
            }
        }
        match (owner, owners, claims) {
            (Some(owner), 1, 1) => Some(self.classify(owner, name)),
            (_, 0, _) => None,
            _ => Some(Resolution::Unknown),
        }
    }

    /// How `name` read from `source` resolves: unknown when the source claims it twice, through the one member of a join group that claims it.
    fn classify(&self, source: &Source, name: &str) -> Resolution {
        match (&source.kind, claim_count(source, name)) {
            (_, 2..) => Resolution::Unknown,
            (SourceKind::Group(members), _) => members
                .iter()
                .find(|member| claim_count(member, name) == 1)
                .map_or(Resolution::Unknown, |member| self.classify(member, name)),
            _ if self.is_target(source) => Resolution::Target,
            _ => Resolution::Other,
        }
    }

    fn is_target(&self, source: &Source) -> bool {
        match &source.kind {
            SourceKind::Table {
                name,
                qualified: false,
            } => self.target.target_tables.contains(name),
            SourceKind::Cte(name) => self.target_ctes.contains(name),
            SourceKind::Group(members) => self.has_target(members),
            _ => false,
        }
    }

    fn has_target(&self, sources: &[Source]) -> bool {
        sources.iter().any(|source| self.is_target(source))
    }

    fn record_stars(&mut self, select: &Select, sources: &[Source], role: &str) {
        for item in &select.expressions {
            let covers: bool = match star_table(item) {
                Some(None) => self.has_target(sources),
                Some(Some(qualifier)) => source_named(&[sources], &qualifier)
                    .is_some_and(|source| self.is_target(source)),
                None => false,
            };
            if covers {
                let span = star_span(item);
                self.sites.stars.push(ScopedSpan {
                    start: span.map(|span| span.start),
                    end: span.map(|span| span.end),
                    scope: role.to_owned(),
                });
            }
        }
    }

    fn record_joins(&mut self, select: &Select, sources: &[Source], role: &str) {
        if !self.has_target(sources) {
            return;
        }
        for join in level_relations(select).joins {
            let natural: bool = matches!(
                join.kind,
                JoinKind::Natural
                    | JoinKind::NaturalLeft
                    | JoinKind::NaturalRight
                    | JoinKind::NaturalFull
            );
            let using = join
                .using
                .iter()
                .find(|identifier| identifier.name.to_lowercase() == self.target.column);
            if natural || using.is_some() {
                let span = using.and_then(|identifier| identifier.span);
                self.sites.joins.push(ScopedSpan {
                    start: span.map(|span| span.start),
                    end: span.map(|span| span.end),
                    scope: role.to_owned(),
                });
            }
        }
    }

    fn record_outputs(&mut self, select: &Select, role: &str) {
        let name: &str = role.strip_prefix(CTE_SCOPE_PREFIX).unwrap_or(role);
        if !self.target.output_ctes.contains(&name.to_lowercase()) {
            return;
        }
        for item in &select.expressions {
            match item {
                Expression::Alias(alias)
                    if alias.alias.name.to_lowercase() == self.target.column =>
                {
                    self.sites.outputs.push(OutputSite {
                        scope: role.to_owned(),
                        start: None,
                        end: None,
                        alias_start: alias.alias.span.map(|span| span.start),
                        alias_end: alias.alias.span.map(|span| span.end),
                    });
                }
                Expression::Column(column) if self.names_target(column) => {
                    let range = column_range(column);
                    self.sites.outputs.push(OutputSite {
                        scope: role.to_owned(),
                        start: range.map(|(start, _)| start),
                        end: range.map(|(_, end)| end),
                        alias_start: None,
                        alias_end: None,
                    });
                }
                item if star_table(item).is_some() => {
                    self.sites.star_outputs.push(role.to_owned());
                }
                _ => {}
            }
        }
    }
}

/// The source a qualifier names, in the innermost level that has it.
fn source_named<'s>(chain: &[&'s [Source]], qualifier: &str) -> Option<&'s Source> {
    for level in chain {
        for source in *level {
            if source.alias.to_lowercase() == qualifier {
                return Some(source);
            }
        }
    }
    None
}

fn claim_count(source: &Source, name: &str) -> usize {
    source
        .columns
        .iter()
        .filter(|listed| listed.as_str() == name)
        .count()
}

/// The nodes of `query`'s select outside its CTE bodies, derived tables and subqueries, and those subqueries.
fn level_nodes<'a>(query: &'a Expression, select: &'a Select) -> LevelNodes<'a> {
    let mut skipped: HashSet<*const Expression> = select
        .with
        .iter()
        .flat_map(|with| &with.ctes)
        .map(|cte| std::ptr::from_ref(&cte.this))
        .collect();
    let mut level = LevelNodes {
        nodes: Vec::new(),
        subqueries: Vec::new(),
        derived: Vec::new(),
    };
    for relation in level_relations(select).relations {
        if let Some(derived) = derived_subquery(relation).filter(|subquery| !subquery.lateral) {
            skipped.insert(std::ptr::from_ref(relation));
            level.derived.push(&derived.this);
        }
    }
    let mut pending: Vec<&'a Expression> = query.children();
    pending.reverse();
    while let Some(node) = pending.pop() {
        if skipped.contains(&std::ptr::from_ref(node)) {
            continue;
        }
        if is_query(node) {
            level.subqueries.push(node);
            continue;
        }
        level.nodes.push(node);
        pending.extend(node.children().into_iter().rev());
    }
    level
}
