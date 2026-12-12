//! `_get_values`, `_get_value` and `_check_value`, `ArgumentError` names, and `--var` folding.

use serde_json::{Map, Value as Json};
use sqlbuild_core::text::main::python_str_repr::python_str_repr;

use crate::argv::_helpers::parsing::Run;
use crate::argv::constants::PATH_CONVERTER;
use crate::argv::models::{ActionSpec, Default, Nargs, ParserSpec, TypeFailure, Value};

const VAR_OPTION: &str = "--var";
const VARS_OPTION: &str = "--vars";
const END_OF_OPTIONS: &str = "--";

/// `_get_action_name`: how errors name an action, if it has a name.
pub(crate) fn action_name(action: &ActionSpec) -> Option<String> {
    if !action.option_strings.is_empty() {
        return Some(action.option_strings.join("/"));
    }
    if let Some(Some(metavar)) = &action.metavar {
        return Some(metavar.clone());
    }
    if let Some(dest) = &action.dest {
        return Some(dest.clone());
    }
    action
        .choices
        .as_ref()
        .filter(|choices| !choices.is_empty())
        .map(|choices| format!("{{{}}}", choices.join(",")))
}

/// `str(ArgumentError(action, message))`.
pub(crate) fn argument_error(action: &ActionSpec, message: &str) -> String {
    match action_name(action) {
        Some(name) => format!("argument {name}: {message}"),
        None => message.to_owned(),
    }
}

impl Run<'_> {
    /// `_get_values`: the converted value an action is called with, or `None` for `SUPPRESS`.
    pub(crate) fn action_values(
        &mut self,
        action: &ActionSpec,
        args: &[String],
    ) -> Result<Option<Value>, String> {
        let positional: bool = action.option_strings.is_empty();
        if args.is_empty() && matches!(action.nargs, Nargs::Optional | Nargs::Attached) {
            let value: Value = if positional {
                match &action.default {
                    Default::Suppress => return Ok(None),
                    Default::Value(value) => value.clone(),
                }
            } else {
                action.constant.clone()
            };
            return match value {
                Value::Str(text) => self.converted_value(action, &text).map(Some),
                value => Ok(Some(value)),
            };
        }
        if args.is_empty() && action.nargs == Nargs::ZeroOrMore && positional {
            return Ok(match &action.default {
                Default::Suppress => None,
                Default::Value(Value::None) => Some(Value::List(Vec::new())),
                Default::Value(value) => Some(value.clone()),
            });
        }
        if args.len() == 1
            && matches!(
                action.nargs,
                Nargs::Single | Nargs::Optional | Nargs::Attached
            )
        {
            let value: Value = self.converted_value(action, &args[0])?;
            self.check_value(action, &value)?;
            return Ok(Some(value));
        }
        let mut values: Vec<Value> = Vec::with_capacity(args.len());
        for arg in args {
            values.push(self.converted_value(action, arg)?);
        }
        let checked: &[Value] = if action.nargs == Nargs::Parser {
            values.get(..1).unwrap_or_default()
        } else {
            &values
        };
        for value in checked {
            self.check_value(action, value)?;
        }
        Ok(Some(Value::List(values)))
    }

    /// `_get_value`: apply the action's `type=` converter.
    pub(crate) fn converted_value(
        &mut self,
        action: &ActionSpec,
        text: &str,
    ) -> Result<Value, String> {
        let Some(converter) = action.converter.as_deref() else {
            return Ok(Value::Str(text.to_owned()));
        };
        if converter == PATH_CONVERTER {
            return Ok(Value::Path(text.to_owned()));
        }
        match self.host.convert(converter, text) {
            Ok(value) => Ok(value),
            Err(TypeFailure::ArgumentType(message)) => Err(argument_error(action, &message)),
            Err(TypeFailure::Invalid) => Err(argument_error(
                action,
                &format!("invalid {converter} value: {}", self.host.repr(text)),
            )),
        }
    }

    /// `_check_value`: a converted value must be one of the action's choices.
    fn check_value(&self, action: &ActionSpec, value: &Value) -> Result<(), String> {
        let Some(choices) = &action.choices else {
            return Ok(());
        };
        let Value::Str(text) = value else {
            return Ok(());
        };
        if choices.iter().any(|choice| choice == text) {
            return Ok(());
        }
        if let Some((_, instead)) = action
            .removed_choices
            .iter()
            .find(|(removed, _)| removed == text)
        {
            return Err(argument_error(
                action,
                &format!("{} was removed; {instead}", self.host.repr(text)),
            ));
        }
        let listed: Vec<String> = choices
            .iter()
            .map(|choice| python_str_repr(choice))
            .collect();
        Err(argument_error(
            action,
            &format!(
                "invalid choice: {} (choose from {})",
                self.host.repr(text),
                listed.join(", ")
            ),
        ))
    }
}

/// Whether `parser` defines `--var`, so its arguments are folded with `merged_vars`.
pub(crate) fn takes_var(parser: &ParserSpec) -> bool {
    parser.actions.iter().any(defines_var)
}

/// Whether `action` is `--var`.
fn defines_var(action: &ActionSpec) -> bool {
    action
        .option_strings
        .iter()
        .any(|option| option == VAR_OPTION)
}

/// `args` with every `--var KEY=VALUE` folded into one `--vars` object, or why they don't fold.
pub(crate) fn merged_vars(args: &[String]) -> Result<Vec<String>, String> {
    let end: usize = args
        .iter()
        .position(|arg| arg == END_OF_OPTIONS)
        .unwrap_or(args.len());
    let mut kept: Vec<String> = Vec::with_capacity(args.len());
    let mut first: Option<usize> = None;
    let mut base: Option<(String, Vec<String>)> = None;
    let mut set: Vec<(String, String)> = Vec::new();
    let mut index: usize = 0;
    while index < end {
        let arg: &String = &args[index];
        let (option, attached): (&str, Option<&str>) = if arg == VAR_OPTION || arg == VARS_OPTION {
            (arg.as_str(), None)
        } else if let Some(value) = arg.strip_prefix("--var=") {
            (VAR_OPTION, Some(value))
        } else if let Some(value) = arg.strip_prefix("--vars=") {
            (VARS_OPTION, Some(value))
        } else {
            kept.push(arg.clone());
            index += 1;
            continue;
        };
        let value: String = match attached {
            Some(value) => value.to_owned(),
            None => {
                index += 1;
                match args[..end].get(index) {
                    Some(value) if !value.starts_with('-') => value.clone(),
                    _ => return Err(format!("argument {option}: expected one argument")),
                }
            }
        };
        index += 1;
        first.get_or_insert(kept.len());
        if option == VAR_OPTION {
            set.push(var_entry(&value)?);
        } else {
            base = Some((value, args[index..end].to_vec()));
        }
    }
    let object: Option<Result<Map<String, Json>, VarsFault>> =
        base.as_ref().map(|(text, rest)| vars_object(text, rest));
    if let Some(Err(VarsFault::Shell(message))) = &object {
        return Err(message.clone());
    }
    let Some(first) = first.filter(|_| !set.is_empty()) else {
        return Ok(args.to_vec());
    };
    let mut merged: Map<String, Json> = match object {
        Some(Ok(object)) => object,
        Some(Err(VarsFault::Shell(message) | VarsFault::Json(message))) => return Err(message),
        None => Map::new(),
    };
    let mut seen: Vec<&str> = Vec::with_capacity(set.len());
    for (key, value) in &set {
        if seen.contains(&key.as_str()) {
            return Err(format!("argument --var: {key} is given twice"));
        }
        seen.push(key);
        let value: Json =
            serde_json::from_str(value).unwrap_or_else(|_| Json::String(value.clone()));
        merged.insert(key.clone(), value);
    }
    let merged: String = Json::Object(merged).to_string();
    kept.splice(first..first, [VARS_OPTION.to_owned(), merged]);
    kept.extend(args[end..].iter().cloned());
    Ok(kept)
}

/// The key and value text of one `--var KEY=VALUE`.
fn var_entry(text: &str) -> Result<(String, String), String> {
    if text.starts_with('{') {
        return Err(format!(
            "argument --var: expected KEY=VALUE; for a JSON object of variables use --vars, not --var {text:?}"
        ));
    }
    match text.split_once('=') {
        Some((key, value)) if !key.is_empty() => Ok((key.to_owned(), value.to_owned())),
        _ => Err(format!(
            "argument --var: expected KEY=VALUE, such as --var source_schema=STAGING, not {text:?}"
        )),
    }
}

/// Why a `--vars` value holds no object.
enum VarsFault {
    /// Quoting a shell undid: the value was split at a space, or its double quotes were removed.
    Shell(String),
    /// Anything else: not JSON, or not an object.
    Json(String),
}

/// The object a `--vars` value holds, or why it doesn't. `rest` is what follows the value on the command line.
fn vars_object(text: &str, rest: &[String]) -> Result<Map<String, Json>, VarsFault> {
    let error = match serde_json::from_str::<Json>(text) {
        Ok(Json::Object(object)) => return Ok(object),
        Ok(_) => {
            return Err(VarsFault::Json(
                "argument --vars: --vars must be a JSON object".to_owned(),
            ));
        }
        Err(error) => error,
    };
    let quoting: &str = "quote the whole object, as in --vars '{\"key\": \"value\"}', or set each variable with --var KEY=VALUE";
    let opener: Option<char> = text.chars().next().filter(|c| matches!(c, '{' | '['));
    let closer: Option<char> = opener.map(|c| if c == '{' { '}' } else { ']' });
    let continued: Option<&String> = rest
        .iter()
        .take_while(|arg| !arg.starts_with('-'))
        .find(|arg| closer.is_some_and(|closer| arg.trim_end().ends_with(closer)));
    if let Some(continued) = continued {
        return Err(VarsFault::Shell(format!(
            "argument --vars: the command was split at a space inside the --vars JSON, which continues in {continued:?}; {quoting}"
        )));
    }
    if opener.is_some() && text.contains(':') && !text.contains('"') {
        return Err(VarsFault::Shell(format!(
            "argument --vars: --vars must be valid JSON ({error}), and its double quotes were removed, as a shell does with an unquoted value; {quoting}"
        )));
    }
    Err(VarsFault::Json(format!(
        "argument --vars: --vars must be valid JSON: {error}"
    )))
}
