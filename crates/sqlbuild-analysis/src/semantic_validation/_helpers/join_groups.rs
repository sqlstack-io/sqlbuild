//! Polyglot's unknown-qualifier findings for a member of an aliased join group read inside that group.

use polyglot_sql::expressions::{Identifier, JoinedTable};
use polyglot_sql::{
    Dialect, DialectType, Expression, ExpressionWalk, ValidationResult, ValidationSeverity,
};

use crate::parse_guard::main::polyglot_parse_options::polyglot_parse_options;

/// Polyglot's code for a qualifier that names no visible relation.
const UNKNOWN_QUALIFIER_CODE: &str = "E222";

/// Dialects whose engine refuses an aliased join group, so a read of its members stays unknown.
const GROUP_ALIAS_REFUSING_DIALECTS: [DialectType; 3] = [
    DialectType::BigQuery,
    DialectType::Snowflake,
    DialectType::TSQL,
];

/// `result` without unknown qualifiers that name a member of the aliased join group they are read in, except where the engine refuses aliased join groups.
pub(crate) fn without_group_member_qualifiers(
    sql: &str,
    dialect: DialectType,
    mut result: ValidationResult,
) -> ValidationResult {
    if GROUP_ALIAS_REFUSING_DIALECTS.contains(&dialect)
        || !result
            .errors
            .iter()
            .any(|error| error.code == UNKNOWN_QUALIFIER_CODE)
    {
        return result;
    }
    let Ok(statements) = Dialect::get(dialect).parse_with_options(sql, &polyglot_parse_options())
    else {
        return result;
    };
    let reads: Vec<usize> = statements
        .iter()
        .flat_map(|statement| statement.dfs())
        .flat_map(member_reads)
        .collect();
    result.errors.retain(|error| {
        error.code != UNKNOWN_QUALIFIER_CODE
            || error.start.is_none_or(|start| !reads.contains(&start))
    });
    result.valid = !result
        .errors
        .iter()
        .any(|error| error.severity == ValidationSeverity::Error);
    result
}

/// Where each qualifier inside `node`, an aliased join group, that names a member visible where it is read starts.
fn member_reads(node: &Expression) -> Vec<usize> {
    aliased_group(node)
        .map(group_scopes)
        .unwrap_or_default()
        .into_iter()
        .flat_map(scope_reads)
        .collect()
}

/// Where each qualifier in `scope` that names one of its visible members starts.
fn scope_reads((expression, members): (&Expression, Vec<&Identifier>)) -> Vec<usize> {
    expression
        .dfs()
        .filter_map(|inner| match inner {
            Expression::Column(column) => column.table.as_ref(),
            _ => None,
        })
        .filter(|qualifier| names_any(&members, qualifier))
        .filter_map(qualifier_start)
        .collect()
}

/// Each ON clause of `group` and of the unaliased groups in it, and each lateral subquery, with the members visible there.
fn group_scopes(group: &JoinedTable) -> Vec<(&Expression, Vec<&Identifier>)> {
    let mut visible: Vec<&Identifier> = exposed_names(&group.left);
    let mut scopes: Vec<(&Expression, Vec<&Identifier>)> = item_scopes(&group.left, &[]);
    for join in &group.joins {
        scopes.extend(item_scopes(&join.this, &visible));
        visible.extend(exposed_names(&join.this));
        scopes.extend(join.on.iter().map(|on| (on, visible.clone())));
    }
    scopes
}

/// The scopes inside one FROM item of a group, after `visible` members: an unaliased group's own, or a lateral subquery.
fn item_scopes<'a>(
    item: &'a Expression,
    visible: &[&'a Identifier],
) -> Vec<(&'a Expression, Vec<&'a Identifier>)> {
    match item {
        Expression::JoinedTable(group) if group.alias.is_none() => group_scopes(group),
        Expression::Paren(paren) => item_scopes(&paren.this, visible),
        Expression::Subquery(subquery) if subquery.lateral => vec![(item, visible.to_vec())],
        Expression::Lateral(_) => vec![(item, visible.to_vec())],
        _ => Vec::new(),
    }
}

/// Whether `qualifier` names one of `members`.
fn names_any(members: &[&Identifier], qualifier: &Identifier) -> bool {
    members.iter().any(|member| same_name(member, qualifier))
}

/// Where `qualifier` starts in the SQL, when the parser recorded it.
fn qualifier_start(qualifier: &Identifier) -> Option<usize> {
    qualifier.span.map(|span| span.start)
}

/// The names the members of `group` make visible inside it.
fn member_names(group: &JoinedTable) -> Vec<&Identifier> {
    exposed_names(&group.left)
        .into_iter()
        .chain(
            group
                .joins
                .iter()
                .flat_map(|join| exposed_names(&join.this)),
        )
        .collect()
}

/// The join `node` aliases, written `(a JOIN b ON ..) AS j` or with the join in further parentheses.
fn aliased_group(node: &Expression) -> Option<&JoinedTable> {
    match node {
        Expression::JoinedTable(group) if group.alias.is_some() => Some(group),
        Expression::Alias(alias) => parenthesized_join(&alias.this),
        _ => None,
    }
}

/// The join `item` holds, in any number of parentheses.
fn parenthesized_join(item: &Expression) -> Option<&JoinedTable> {
    match item {
        Expression::JoinedTable(group) => Some(group),
        Expression::Paren(paren) => parenthesized_join(&paren.this),
        _ => None,
    }
}

/// The names a join group's FROM item makes visible to the group: its alias, or each member's of an unaliased group.
fn exposed_names(item: &Expression) -> Vec<&Identifier> {
    match item {
        Expression::Table(table) => vec![table.alias.as_ref().unwrap_or(&table.name)],
        Expression::Subquery(subquery) => subquery.alias.iter().collect(),
        Expression::JoinedTable(group) => match &group.alias {
            Some(alias) => vec![alias],
            None => member_names(group),
        },
        Expression::Paren(paren) => exposed_names(&paren.this),
        Expression::Alias(alias) => vec![&alias.alias],
        _ => Vec::new(),
    }
}

/// Whether two names match: exactly when either is quoted, else ignoring ASCII case.
fn same_name(left: &Identifier, right: &Identifier) -> bool {
    match left.quoted || right.quoted {
        true => left.name == right.name,
        false => left.name.eq_ignore_ascii_case(&right.name),
    }
}
