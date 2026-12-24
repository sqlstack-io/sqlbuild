//! Polyglot's unknown-qualifier findings for a member of an aliased join group read inside that group.

use polyglot_sql::expressions::{Identifier, JoinedTable};
use polyglot_sql::{
    Dialect, DialectType, Expression, ExpressionWalk, ValidationResult, ValidationSeverity,
};

use crate::parse_guard::main::polyglot_parse_options::polyglot_parse_options;

/// Polyglot's code for a qualifier that names no visible relation.
const UNKNOWN_QUALIFIER_CODE: &str = "E222";

/// `result` without unknown qualifiers that name a member of the aliased join group they are read in, except on Snowflake, which refuses aliased join groups.
pub(crate) fn without_group_member_qualifiers(
    sql: &str,
    dialect: DialectType,
    mut result: ValidationResult,
) -> ValidationResult {
    if dialect == DialectType::Snowflake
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

/// Where each qualifier inside `node`, an aliased join group, that names one of its members starts.
fn member_reads(node: &Expression) -> Vec<usize> {
    let Some(group) = aliased_group(node) else {
        return Vec::new();
    };
    let members: Vec<&Identifier> = member_names(group);
    group
        .left
        .dfs()
        .chain(group.joins.iter().flat_map(|join| join.this.dfs()))
        .chain(
            group
                .joins
                .iter()
                .filter_map(|join| join.on.as_ref())
                .flat_map(|on| on.dfs()),
        )
        .filter_map(|inner| match inner {
            Expression::Column(column) => column.table.as_ref(),
            _ => None,
        })
        .filter(|qualifier| names_any(&members, qualifier))
        .filter_map(qualifier_start)
        .collect()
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
