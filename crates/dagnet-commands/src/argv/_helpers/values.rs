//! `_get_values`, `_get_value` and `_check_value`, `ArgumentError` names, and merging `--vars` values.

use dagnet_core::text::main::python_str_repr::python_str_repr;
use serde_json::{Map, Value as Json};

use crate::argv::constants::{OPTIONS_TERMINATOR, PATH_CONVERTER, PREFIX_CHARS};
use crate::argv::models::Run;
use crate::argv::models::{ActionSpec, Default, Nargs, ParserSpec, TypeFailure, Value};

const VARS_OPTION: &str = "--vars";
const QUOTING: &str = "quote the whole object, as in --vars '{\"key\": \"value\"}', or set each variable with --vars KEY=VALUE";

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

/// `args` with every `--vars` value merged into one where the first was; a lone JSON object stays as written.
pub(crate) fn merged_vars(parser: &ParserSpec, args: Vec<String>) -> Result<Vec<String>, String> {
    if !parser
        .option_actions
        .iter()
        .any(|(option, _)| option == VARS_OPTION)
    {
        return Ok(args);
    }
    let end: usize = args
        .iter()
        .position(|arg| arg == OPTIONS_TERMINATOR)
        .unwrap_or(args.len());
    let mut kept: Vec<String> = Vec::with_capacity(args.len());
    let mut first: Option<usize> = None;
    let mut values: Vec<(String, usize)> = Vec::new();
    let mut index: usize = 0;
    while index < end {
        let arg: &String = &args[index];
        index += 1;
        let Some(attached) = vars_option(parser, arg) else {
            kept.push(arg.clone());
            continue;
        };
        let value: String = match attached {
            Some(value) => value.to_owned(),
            None => match args[..end].get(index) {
                Some(value) if !value.starts_with(PREFIX_CHARS) => {
                    index += 1;
                    value.clone()
                }
                _ => return Err(format!("argument {VARS_OPTION}: expected one argument")),
            },
        };
        first.get_or_insert(kept.len());
        values.push((value, index));
    }
    let Some(first) = first else {
        return Ok(args);
    };
    for (value, after) in &values {
        if let Some(message) = shell_fault(value, &args[*after..end]) {
            return Err(format!("argument {VARS_OPTION}: {message}"));
        }
    }
    if matches!(values.as_slice(), [(value, _)] if value.trim_start().starts_with('{')) {
        return Ok(args);
    }
    let texts: Vec<&str> = values.iter().map(|(value, _)| value.as_str()).collect();
    let merged: Json = Json::Object(
        Value::merge_vars(&texts)
            .map_err(|message| format!("argument {VARS_OPTION}: {message}"))?,
    );
    kept.splice(first..first, [VARS_OPTION.to_owned(), merged.to_string()]);
    kept.extend(args[end..].iter().cloned());
    Ok(kept)
}

/// For `--vars` or an abbreviation the parser would read as it: the value attached with `=`, if any.
fn vars_option<'a>(parser: &ParserSpec, arg: &'a str) -> Option<Option<&'a str>> {
    let (prefix, attached): (&str, Option<&str>) = match arg.split_once('=') {
        Some((prefix, attached)) => (prefix, Some(attached)),
        None => (arg, None),
    };
    if prefix.len() <= OPTIONS_TERMINATOR.len() || !VARS_OPTION.starts_with(prefix) {
        return None;
    }
    let only: bool = prefix == VARS_OPTION
        || parser
            .option_actions
            .iter()
            .filter(|(option, _)| option.starts_with(prefix))
            .count()
            == 1;
    only.then_some(attached)
}

/// How a shell undid the quoting of a `--vars` JSON object: split at a space into `rest`, or unquoted.
fn shell_fault(text: &str, rest: &[String]) -> Option<String> {
    if !text.trim_start().starts_with('{') {
        return None;
    }
    let error: serde_json::Error = serde_json::from_str::<Json>(text).err()?;
    let continued: Option<&String> = rest
        .iter()
        .take_while(|arg| !arg.starts_with(PREFIX_CHARS))
        .find(|arg| arg.trim_end().ends_with('}'));
    if let Some(continued) = continued {
        return Some(format!(
            "the command was split at a space inside the --vars JSON, which continues in {continued:?}; {QUOTING}"
        ));
    }
    if text.contains(':') && !text.contains('"') {
        return Some(format!(
            "--vars must be valid JSON ({error}), and its double quotes were removed, as a shell does with an unquoted value; {QUOTING}"
        ));
    }
    None
}

/// The variables `--vars` values set, each a JSON object or `KEY=VALUE`, merged so a later one wins per key.
impl Value {
    pub fn merge_vars<S: AsRef<str>>(values: &[S]) -> Result<Map<String, Json>, String> {
        let mut merged: Map<String, Json> = Map::new();
        for value in values {
            let value: &str = value.as_ref();
            if value.trim_start().starts_with('{') {
                match serde_json::from_str::<Json>(value) {
                    Ok(Json::Object(object)) => merged.extend(object),
                    Ok(_) => return Err("--vars must be a JSON object".to_owned()),
                    Err(error) => return Err(format!("--vars must be valid JSON: {error}")),
                }
                continue;
            }
            let Some((key, text)) = value.split_once('=').filter(|(key, _)| !key.is_empty()) else {
                return Err(format!(
                    "--vars must be a JSON object or KEY=VALUE, such as --vars '{{\"day\": 7}}' or --vars day=7, not {value:?}"
                ));
            };
            let parsed: Json =
                serde_json::from_str(text).unwrap_or_else(|_| Json::String(text.to_owned()));
            merged.insert(key.to_owned(), parsed);
        }
        Ok(merged)
    }
}
