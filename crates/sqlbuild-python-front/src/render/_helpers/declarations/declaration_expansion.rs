//! Enum and constant references expanded natively, for model queries and every other caller.

use crate::render::models::DeclarationExpansion;
use crate::render::models::ExpandedDeclarations;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult};
use pyo3::types::{
    PyDict, PyDictMethods, PyInt, PyString, PyStringMethods, PyTuple, PyTupleMethods,
};
use sqlbuild_analysis::compiled_project::errors::DeclarationError;
use sqlbuild_analysis::compiled_project::main::declaration_error_message::declaration_error_message;
use sqlbuild_analysis::compiled_project::main::enum_member_literal::enum_member_literal;
use sqlbuild_analysis::compiled_project::main::splice_declarations::splice_declarations;
use sqlbuild_analysis::compiled_project::models::{
    DeclarationSplice, InaccessibleDeclaration, SplicedSql,
};
use sqlbuild_analysis::sql_macros::models::{ExpandedText, TypedCall};
use sqlbuild_sqltext::sql_scan::main::bounded_expansions::bounded_expansions;
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;

use crate::render::_helpers::sql_macros::sql_macro_host::{
    expanded_sql_macro_calls, is_sql_macro_reference, reject_bare_macro_calls,
};
use crate::sqltext::main::interpolated::interpolated;
use crate::sqltext::models::InterpolationSources;
use crate::sqltext::models::ScannedReference;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_base::records::main::registry::native_attr::native_attr;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::NativeAttr;
use sqlbuild_python_base::records::types::RecordId;

const ENUM_REFERENCE_KIND: u8 = 0;
const ENUM_KIND: &str = "enum";
const CONSTANT_KIND: &str = "constant";
const ENUMS: &str = "enums";
const CONSTANTS: &str = "constants";
const INACCESSIBLE_ENUMS: &str = "inaccessible_enums";
const INACCESSIBLE_CONSTANTS: &str = "inaccessible_constants";
const ENUM_VISIBILITY: &str = "enum_visibility";
const CONSTANT_VISIBILITY: &str = "constant_visibility";
const MEMBERS: &str = "members";
const NAME: &str = "name";
const VALUE: &str = "value";
const KIND: &str = "kind";
const PATH: &str = "path";
const LINE: &str = "line";
const COLUMN: &str = "column";
const SCOPE: &str = "scope";
const OWNING_PATH: &str = "owning_path";
const OWNERSHIP_ROOT: &str = "ownership_root";
const IDENTITY: &str = "identity";
const OWNER: &str = "owner";
const DECLARATION: &str = "declaration";
const THROUGH: &str = "through";
const CONSUMER: &str = "consumer";
const ENUM_MEMBER: &str = "enum_member";

/// Splice each reference in order, raising the attachment's error for the first bad one.
pub(crate) fn expand_declarations<'py>(
    request: &DeclarationExpansion<'_, 'py>,
) -> PyResult<ExpandedDeclarations<'py>> {
    reject_bare_macro_calls(request)?;
    let mut splices: Vec<DeclarationSplice> = Vec::with_capacity(request.references.len());
    let mut usages: Vec<Bound<'py, PyAny>> = Vec::new();
    let call_starts: Vec<usize> = request
        .references
        .iter()
        .filter(|reference| is_sql_macro_reference(reference.kind))
        .map(|reference| reference.start)
        .collect();
    let (mut call_texts, sql_macros, sql_macro_checks) = if call_starts.is_empty() {
        (
            Vec::<ExpandedText>::new().into_iter(),
            Vec::new(),
            Vec::new(),
        )
    } else {
        let (texts, facts) = expanded_sql_macro_calls(request, &call_starts)?;
        usages.extend(facts.usages);
        (texts.into_iter(), facts.names, facts.checks)
    };
    let mut call_splices: Vec<(usize, Vec<TypedCall>)> = Vec::new();
    for ScannedReference {
        kind,
        name,
        member,
        start,
        end,
    } in request.references
    {
        if is_sql_macro_reference(*kind) {
            let expanded: ExpandedText = call_texts.next().unwrap_or_default();
            if !expanded.calls.is_empty() {
                call_splices.push((splices.len(), expanded.calls));
            }
            splices.push(DeclarationSplice {
                start: *start,
                end: *end,
                replacement: expanded.sql,
            });
            continue;
        }
        let (replacement, visibility) = if *kind == ENUM_REFERENCE_KIND {
            enum_text(request, name, member.as_deref())?
        } else {
            constant_text(request, name)?
        };
        if let Some(consumer) = &request.consumer.identity {
            for record in usage_visibility(&visibility, request.consumer.relationship_visibility)? {
                usages.push(usage(consumer, &record, member.as_deref())?);
            }
        }
        splices.push(DeclarationSplice {
            start: *start,
            end: *end,
            replacement,
        });
    }
    if let Some(code) = request.stop {
        return Err(compile_error(request, &DeclarationError::ScanStop(code)));
    }
    let syntax: Option<&LexicalSyntax> = request.sql_macros.and_then(|source| source.syntax);
    let (splices, leads) = bound_splices(request.sql, splices, syntax);
    for (index, lead) in leads {
        for (_, calls) in call_splices
            .iter_mut()
            .filter(|(splice, _)| *splice == index)
        {
            for call in calls {
                call.start += lead;
                call.end += lead;
            }
        }
    }
    let spliced: SplicedSql = splice_declarations(request.sql, &splices);
    let typed_calls: Vec<TypedCall> = spliced_call_positions(&spliced, call_splices);
    Ok(ExpandedDeclarations {
        spliced,
        usages,
        sql_macros,
        sql_macro_checks,
        typed_calls,
    })
}

/// Bound each character-indexed replacement against comments, returning how far each changed one moved.
fn bound_splices(
    sql: &str,
    mut splices: Vec<DeclarationSplice>,
    syntax: Option<&LexicalSyntax>,
) -> (Vec<DeclarationSplice>, Vec<(usize, usize)>) {
    if splices.is_empty() {
        return (splices, Vec::new());
    }
    let characters: Vec<usize> = if sql.is_ascii() {
        Vec::new()
    } else {
        sql.char_indices()
            .map(|(offset, _)| offset)
            .chain([sql.len()])
            .collect()
    };
    let byte = |position: usize| characters.get(position).copied().unwrap_or(position);
    let expansions: Vec<(usize, usize, &str)> = splices
        .iter()
        .map(|splice| {
            (
                byte(splice.start),
                byte(splice.end),
                splice.replacement.as_str(),
            )
        })
        .collect();
    let bounded = bounded_expansions(sql, &expansions, syntax);
    let mut leads: Vec<(usize, usize)> = Vec::with_capacity(bounded.len());
    for expansion in bounded {
        splices[expansion.index].replacement = expansion.text;
        leads.push((expansion.index, expansion.lead));
    }
    (splices, leads)
}

/// Each call text's typed calls moved to where its splice landed in `spliced`, by byte.
fn spliced_call_positions(
    spliced: &SplicedSql,
    call_splices: Vec<(usize, Vec<TypedCall>)>,
) -> Vec<TypedCall> {
    let mut typed: Vec<TypedCall> = Vec::new();
    if call_splices.is_empty() {
        return typed;
    }
    let ascii: bool = spliced.sql.is_ascii();
    let mut characters = spliced.sql.char_indices().map(|(offset, _)| offset);
    let mut seen: usize = 0;
    let mut last: usize = 0;
    for (index, calls) in call_splices {
        let Some(span) = spliced.spans.get(index) else {
            continue;
        };
        let offset: usize = if ascii {
            span.output_start
        } else {
            if span.output_start >= seen {
                last = characters
                    .nth(span.output_start - seen)
                    .unwrap_or(spliced.sql.len());
                seen = span.output_start + 1;
            }
            last
        };
        typed.extend(calls.into_iter().map(|call| TypedCall {
            start: call.start + offset,
            end: call.end + offset,
            ..call
        }));
    }
    typed
}

fn enum_text<'py>(
    request: &DeclarationExpansion<'_, 'py>,
    name: &str,
    member: Option<&str>,
) -> PyResult<(String, Bound<'py, PyAny>)> {
    let declaration: Bound<'py, PyAny> = visible_declaration(request, ENUM_KIND, name)?;
    let member: &str = member.unwrap_or_default();
    let mut members: Vec<String> = Vec::new();
    for candidate in declaration.getattr(MEMBERS)?.try_iter()? {
        let candidate: Bound<'py, PyAny> = candidate?;
        let candidate_name: String = candidate.getattr(NAME)?.extract()?;
        if candidate_name == member {
            let value: Bound<'py, PyAny> = candidate.getattr(VALUE)?;
            let literal: String =
                enum_member_literal(&value.str()?.to_string(), value.is_instance_of::<PyInt>());
            return Ok((literal, visibility(request, ENUM_VISIBILITY, name)?));
        }
        members.push(candidate_name);
    }
    Err(compile_error(
        request,
        &DeclarationError::UnknownMember {
            name: name.to_owned(),
            member: member.to_owned(),
            members,
        },
    ))
}

/// Expand only declaration-owned text, before binding arguments supplied by a caller.
pub(crate) fn declaration_vars(
    vars: &Bound<'_, PyAny>,
    text: String,
    path: &str,
    (literal, syntax): (bool, Option<&LexicalSyntax>),
) -> PyResult<String> {
    if !text.contains("@@") {
        return Ok(text);
    }
    let sources = InterpolationSources(
        vars.cast()?.clone(),
        None,
        None,
        native_attr(vars.py(), NativeAttr::RenderProjectVarText)?,
        syntax.cloned(),
    );
    let (sql, _, error) = interpolated(sources, &text, path, literal)?;
    if let Some(message) = error {
        return Err(PyErr::from_value(
            error_class(vars.py(), ErrorId::CompileInput)?
                .call1((format!("{path}: {message}"),))?,
        ));
    }
    Ok(sql.unwrap_or(text))
}

/// Keep strings typed until the adapter has quoted them, including collection members.
pub(crate) fn interpolated_value<'py>(
    vars: &Bound<'py, PyAny>,
    value: &Bound<'py, PyAny>,
    declaration: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let payload = native_field(value, VALUE)?;
    let py = value.py();
    let expanded = if let Ok(text) = payload.cast::<PyString>() {
        let text = text.to_str()?;
        if !text.contains("@@") {
            return Ok(value.clone());
        }
        let path: String = native_field(declaration, "relative_path")?
            .str()?
            .extract()?;
        let rendered = declaration_vars(vars, text.to_owned(), &path, (true, None))?;
        PyString::new(py, &rendered).into_any()
    } else if let Ok(items) = payload.cast::<PyTuple>() {
        let mut values = Vec::with_capacity(items.len());
        for item in items.iter() {
            values.push(if let Ok(pair) = item.cast::<PyTuple>() {
                let entry = interpolated_value(vars, &pair.get_item(1)?, declaration)?;
                PyTuple::new(py, [pair.get_item(0)?, entry])?.into_any()
            } else {
                interpolated_value(vars, &item, declaration)?
            });
        }
        PyTuple::new(py, values)?.into_any()
    } else {
        return Ok(value.clone());
    };
    replaced(value, &[(VALUE, expanded)])
}

fn constant_text<'py>(
    request: &DeclarationExpansion<'_, 'py>,
    name: &str,
) -> PyResult<(String, Bound<'py, PyAny>)> {
    let declaration: Bound<'py, PyAny> = visible_declaration(request, CONSTANT_KIND, name)?;
    let rendered: String =
        request
            .rendering
            .render(&declaration, request.consumer.path, request.effective_vars)?;
    Ok((rendered, visibility(request, CONSTANT_VISIBILITY, name)?))
}

/// The visible declaration, or the unknown or inaccessible error for it.
fn visible_declaration<'py>(
    request: &DeclarationExpansion<'_, 'py>,
    kind: &str,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let (visible_attribute, inaccessible_attribute) = if kind == ENUM_KIND {
        (ENUMS, INACCESSIBLE_ENUMS)
    } else {
        (CONSTANTS, INACCESSIBLE_CONSTANTS)
    };
    let visible: Bound<'py, PyDict> = request.context.getattr(visible_attribute)?.cast_into()?;
    if let Some(declaration) = visible.get_item(name)? {
        return Ok(declaration);
    }
    let inaccessible: Bound<'py, PyDict> = request
        .context
        .getattr(inaccessible_attribute)?
        .cast_into()?;
    let error: DeclarationError = match inaccessible.get_item(name)? {
        Some(record) => DeclarationError::Inaccessible {
            kind: kind.to_owned(),
            name: name.to_owned(),
            record: inaccessible_record(&record)?,
        },
        None => DeclarationError::Unknown {
            kind: kind.to_owned(),
            name: name.to_owned(),
            visible: visible.keys().extract()?,
        },
    };
    Err(compile_error(request, &error))
}

fn inaccessible_record(record: &Bound<'_, PyAny>) -> PyResult<InaccessibleDeclaration> {
    let owning_path: Bound<'_, PyAny> = record.getattr(OWNING_PATH)?;
    let owner: String = if owning_path.is_truthy()? {
        owning_path.str()?.to_string()
    } else {
        record
            .getattr(OWNERSHIP_ROOT)?
            .getattr(PATH)?
            .str()?
            .to_string()
    };
    let owner_resource: Bound<'_, PyAny> = record.getattr(IDENTITY)?.getattr(OWNER)?;
    let owner_identity: Option<(String, String)> = if owner_resource.is_none() {
        None
    } else {
        Some((
            owner_resource
                .getattr(KIND)?
                .getattr(VALUE)?
                .str()?
                .to_string(),
            owner_resource.getattr(NAME)?.str()?.to_string(),
        ))
    };
    Ok(InaccessibleDeclaration {
        path: record.getattr(PATH)?.str()?.to_string(),
        line: record.getattr(LINE)?.extract()?,
        column: record.getattr(COLUMN)?.extract()?,
        scope: record.getattr(SCOPE)?.getattr(VALUE)?.str()?.to_string(),
        owner,
        owner_identity,
    })
}

pub(crate) fn visibility<'py>(
    request: &DeclarationExpansion<'_, 'py>,
    attribute: &str,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let records: Bound<'py, PyDict> = request.context.getattr(attribute)?.cast_into()?;
    Ok(records
        .get_item(name)?
        .unwrap_or_else(|| PyTuple::empty(records.py()).into_any()))
}

/// Tests and scenarios record relationship visibility when they have any; others record all.
pub(crate) fn usage_visibility<'py>(
    visibility: &Bound<'py, PyAny>,
    relationship_visibility: bool,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let records: Vec<Bound<'py, PyAny>> = visibility
        .try_iter()?
        .collect::<PyResult<Vec<Bound<'py, PyAny>>>>()?;
    if !relationship_visibility {
        return Ok(records);
    }
    let mut related: Vec<Bound<'py, PyAny>> = Vec::new();
    for record in &records {
        if !record.getattr(THROUGH)?.is_none() {
            related.push(record.clone());
        }
    }
    Ok(if related.is_empty() { records } else { related })
}

pub(crate) fn usage<'py>(
    consumer: &Bound<'py, PyAny>,
    record: &Bound<'py, PyAny>,
    member: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields: Bound<'py, PyDict> = PyDict::new(consumer.py());
    fields.set_item(CONSUMER, consumer)?;
    fields.set_item(DECLARATION, native_field(record, DECLARATION)?)?;
    fields.set_item(THROUGH, native_field(record, THROUGH)?)?;
    fields.set_item(ENUM_MEMBER, member)?;
    new_record(consumer.py(), RecordId::UsageRecord, (), Some(&fields))
}

pub(crate) fn compile_error(
    request: &DeclarationExpansion<'_, '_>,
    error: &DeclarationError,
) -> PyErr {
    let message: String = declaration_error_message(error, request.consumer.path);
    match request.compile_error.call1((message,)) {
        Ok(instance) => PyErr::from_value(instance),
        Err(failure) => failure,
    }
}
