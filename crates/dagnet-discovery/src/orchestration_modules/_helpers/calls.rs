//! Orchestration authoring calls and their literal arguments, read from the ruff tree.

use std::collections::{BTreeMap, BTreeSet};

use ruff_python_ast::{Expr, ExprCall, Stmt};
use ruff_text_size::{Ranged, TextSize};

use crate::cpython_tree::main::source_position::source_position;
use crate::cpython_tree::models::SourceLines;
use crate::orchestration_modules::constants::{
    CALENDAR_CALL, PLATFORM_EVENT_CALL, RUN_EVENT_CALL, RUN_REQUEST_CALL,
    SELECTING_CONDITION_CALLS, SENSOR_CALL,
};
use crate::orchestration_modules::models::{AuthoringModule, LiteralArgument, SourcePosition};

/// The calls a module's `calendar`, `sensor`, condition and `RunRequest` names can make.
const AUTHORING_CALLS: [&str; 9] = [
    CALENDAR_CALL,
    SENSOR_CALL,
    RUN_EVENT_CALL,
    PLATFORM_EVENT_CALL,
    RUN_REQUEST_CALL,
    SELECTING_CONDITION_CALLS[0],
    SELECTING_CONDITION_CALLS[1],
    SELECTING_CONDITION_CALLS[2],
    SELECTING_CONDITION_CALLS[3],
];

/// The 1-based line and column of `offset`.
pub(crate) fn position(lines: &SourceLines, offset: TextSize) -> SourcePosition {
    let (line, column) = source_position(lines, offset);
    SourcePosition {
        line,
        column: column + 1,
    }
}

/// Each local name a top-level `from <authoring module> import ...` binds, with the name it imports and where.
pub(crate) fn imported_names(
    body: &[Stmt],
    authoring: &AuthoringModule,
) -> Vec<(String, String, TextSize)> {
    let mut imported: Vec<(String, String, TextSize)> = Vec::new();
    for statement in body {
        let Stmt::ImportFrom(import) = statement else {
            continue;
        };
        if import.level != 0
            || import
                .module
                .as_ref()
                .is_none_or(|module| module.as_str() != authoring.name)
        {
            continue;
        }
        for alias in &import.names {
            let local = alias.asname.as_ref().unwrap_or(&alias.name);
            imported.push((
                local.as_str().to_owned(),
                alias.name.as_str().to_owned(),
                alias.range().start(),
            ));
        }
    }
    imported
}

/// The dotted names a top-level `import package.orchestration [as x]` or `from package import orchestration [as x]` binds the authoring module to.
pub(crate) fn module_names(body: &[Stmt], authoring: &AuthoringModule) -> BTreeSet<String> {
    let (package, module) = authoring.name.rsplit_once('.').unwrap_or_default();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for statement in body {
        match statement {
            Stmt::Import(import) => names.extend(
                import
                    .names
                    .iter()
                    .filter(|alias| alias.name.as_str() == authoring.name)
                    .map(|alias| alias.asname.as_ref().unwrap_or(&alias.name).to_string()),
            ),
            Stmt::ImportFrom(import)
                if import.level == 0
                    && import
                        .module
                        .as_ref()
                        .is_some_and(|name| name.as_str() == package) =>
            {
                names.extend(
                    import
                        .names
                        .iter()
                        .filter(|alias| alias.name.as_str() == module)
                        .map(|alias| alias.asname.as_ref().unwrap_or(&alias.name).to_string()),
                );
            }
            _ => {}
        }
    }
    names
}

/// `expression` as dotted text when it is a name or a chain of attributes on one.
fn dotted(expression: &Expr) -> Option<String> {
    match expression {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(attribute) => {
            Some(format!("{}.{}", dotted(&attribute.value)?, attribute.attr))
        }
        _ => None,
    }
}

/// Which authoring call `call` is: an imported `calendar`, `sensor` or condition, or one reached as an attribute of the orchestration module.
pub(crate) fn authoring_call(
    call: &ExprCall,
    scope: (&BTreeMap<&str, &str>, &BTreeSet<String>),
) -> Option<&'static str> {
    authoring_name(call.func.as_ref(), scope)
}

/// Which authoring name `expression` is, as `authoring_call` reads a call's function.
pub(crate) fn authoring_name(
    expression: &Expr,
    (imported, modules): (&BTreeMap<&str, &str>, &BTreeSet<String>),
) -> Option<&'static str> {
    let name: &str = match expression {
        Expr::Name(name) => imported.get(name.id.as_str())?,
        Expr::Attribute(attribute) if modules.contains(&dotted(&attribute.value)?) => {
            attribute.attr.as_str()
        }
        _ => return None,
    };
    AUTHORING_CALLS.into_iter().find(|call| *call == name)
}

/// `expression` as a string literal argument, keeping where it starts whatever it is.
pub(crate) fn literal(expression: &Expr, lines: &SourceLines) -> LiteralArgument {
    LiteralArgument {
        value: match expression {
            Expr::StringLiteral(literal) => Some(literal.value.to_str().to_owned()),
            _ => None,
        },
        position: position(lines, expression.range().start()),
    }
}

/// `expression` as a literal tuple or list of strings; `None` for anything else.
pub(crate) fn literal_strings(expression: &Expr) -> Option<Vec<String>> {
    let elements = match expression {
        Expr::Tuple(tuple) => &tuple.elts,
        Expr::List(list) => &list.elts,
        _ => return None,
    };
    elements
        .iter()
        .map(|element| match element {
            Expr::StringLiteral(literal) => Some(literal.value.to_str().to_owned()),
            _ => None,
        })
        .collect()
}
