//! Effective config values read the way the Python validators read the dict, and their durations.

use std::collections::HashMap;
use std::fmt::Display;

use sqlbuild_core::text::main::is_decimal_digit::is_decimal_digit;

use crate::errors::ConfigError;
use crate::model_validation::constants::{
    DAY_UNIT_INDEX, MAX_DURATION_AMOUNT, SETTING_SNIPPET_INDENT,
};
use crate::model_validation::errors::DurationNumberError;
use crate::model_validation::models::ValidationStop;
use crate::types::{AuthoredNode, NodeKind};

const MONTHS_PER_YEAR: u128 = 12;
const UNIT_SECONDS: [u128; 4] = [86_400, 3_600, 60, 1];
const UNITS: [&str; 6] = ["y", "mo", "d", "h", "m", "s"];

/// Config values by string key; Python's `dict.get` never matches other keys.
pub(crate) struct ConfigView<'a, N> {
    values: HashMap<String, N>,
    /// The model name every validator message starts with.
    pub(crate) model_name: &'a str,
}

impl<'a, N: AuthoredNode> ConfigView<'a, N> {
    /// View the entries of one config mapping for the model `model_name`.
    pub(crate) fn new(entries: Vec<(N, N)>, model_name: &'a str) -> Self {
        let mut values: HashMap<String, N> = HashMap::with_capacity(entries.len());
        for (key, value) in entries {
            if let Some(text) = key.text() {
                values.insert(text, value);
            }
        }
        Self { values, model_name }
    }

    /// Return `values[key]` when the key is present, even when its value is `None`.
    pub(crate) fn raw(&self, key: &str) -> Option<&N> {
        self.values.get(key)
    }

    /// Return `values.get(key)` unless it is absent or `None`.
    pub(crate) fn get(&self, key: &str) -> Option<&N> {
        self.values
            .get(key)
            .filter(|value| value.kind() != NodeKind::Null)
    }

    /// Return whether `values.get(key) is not None`.
    pub(crate) fn present(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Return the first of `keys` that is set, in order.
    pub(crate) fn first_present<'k>(&self, keys: &[&'k str]) -> Option<&'k str> {
        keys.iter().copied().find(|key| self.present(key))
    }

    /// Read `get_config_str`: a string, `None`, or the type error it raises for other values.
    pub(crate) fn string(&self, key: &str) -> Result<Option<String>, ValidationStop> {
        match self.get(key) {
            None => Ok(None),
            Some(value) if value.kind() == NodeKind::Str => Ok(value.text()),
            Some(_) => Err(ValidationStop::Error(ConfigError::config_value_type(key))),
        }
    }

    /// Return whether the value equals `text`, as Python's `==` against a string.
    pub(crate) fn equals(&self, key: &str, text: &str) -> bool {
        self.get(key).is_some_and(|value| value.is_text(text))
    }

    /// The validator error `model '<name>': <text>`.
    pub(crate) fn error(&self, text: impl Display) -> ValidationStop {
        ValidationStop::Error(self.config_error(text))
    }

    /// The `CompileInputError` `model '<name>': <text>`.
    pub(crate) fn config_error(&self, text: impl Display) -> ConfigError {
        ConfigError::compile(format!("model '{}': {text}", self.model_name))
    }

    /// Parse `key`'s duration `text`, raising for a duration SQLBuild cannot read exactly.
    pub(crate) fn duration(
        &self,
        key: &str,
        text: &str,
    ) -> Result<Option<Duration>, ValidationStop> {
        self.duration_written_as(key, text, "7d")
    }

    /// Parse `key`'s duration `text`; a raised error's help shows `key '<example>'`.
    pub(crate) fn duration_written_as(
        &self,
        key: &str,
        text: &str,
        example: &str,
    ) -> Result<Option<Duration>, ValidationStop> {
        parse_duration(text).map_err(|error| {
            let (problem, purpose) = match error {
                DurationNumberError::NonAsciiDigits => (
                    "uses digits outside ASCII",
                    format!("write {key} with ASCII digits 0-9"),
                ),
                DurationNumberError::TooLarge => (
                    "has a number larger than a 64-bit integer",
                    format!("use a {key} whose numbers fit in 64 bits"),
                ),
            };
            ValidationStop::Error(
                self.config_error(format!("{key} '{text}' {problem}"))
                    .with_help(model_header_help(&purpose, &format!("{key} '{example}'"))),
            )
        })
    }

    /// The error for an integer `key` beyond 64 bits; `entry` writes the header entry for a bound.
    pub(crate) fn integer_out_of_range(
        &self,
        key: &str,
        value: &N,
        entry: impl Fn(i64) -> String,
    ) -> ValidationStop {
        let (comparison, bound) = if value.python_str().starts_with('-') {
            ("smaller", i64::MIN)
        } else {
            ("larger", i64::MAX)
        };
        ValidationStop::Error(
            self.config_error(format!(
                "{key} {} is {comparison} than a 64-bit integer",
                value.python_str()
            ))
            .with_help(model_header_help(
                &format!("set {key} to a value that fits in 64 bits"),
                &entry(bound),
            )),
        )
    }
}

/// Return the text of a string value, or `None` for another type.
pub(crate) fn text_if_string<N: AuthoredNode>(value: &N) -> Option<String> {
    if value.kind() == NodeKind::Str {
        value.text()
    } else {
        None
    }
}

/// Return whether `text in vocabulary`.
pub(crate) fn one_of(text: &str, vocabulary: &[&str]) -> bool {
    vocabulary.contains(&text)
}

/// Return the vocabulary sorted and joined with `, `, as the Python messages list it.
pub(crate) fn sorted_values(vocabulary: &[&str]) -> String {
    let mut values: Vec<&str> = vocabulary.to_vec();
    values.sort_unstable();
    values.join(", ")
}

/// Read `_string_sequence`: a string, or the strings of a list or tuple.
pub(crate) fn string_sequence<N: AuthoredNode>(value: Option<&N>) -> Vec<String> {
    match value.map(|node| (node.kind(), node)) {
        Some((NodeKind::Str, node)) => node.text().into_iter().collect(),
        Some((NodeKind::List | NodeKind::Tuple, node)) => {
            node.items().iter().filter_map(text_if_string).collect()
        }
        _ => Vec::new(),
    }
}

/// Return whether a value is set and not an empty list or tuple, like `_has_config_value`.
pub(crate) fn has_config_value<N: AuthoredNode>(value: Option<&N>) -> bool {
    value.is_some_and(|node| {
        !matches!(node.kind(), NodeKind::List | NodeKind::Tuple) || !node.items().is_empty()
    })
}

/// Check that a value is a string whose Python `strip()` is non-empty.
pub(crate) fn non_blank_string_check<N: AuthoredNode>(value: &N) -> bool {
    text_if_string(value).is_some_and(|text| !str::trim(&text).is_empty())
}

/// Return whether two names are equal under Python's `str.lower()`.
pub(crate) fn same_lowered(left: &str, right: &str) -> bool {
    python_lower(left) == python_lower(right)
}

/// Return Python's `text.lower()`.
pub(crate) fn python_lower(text: &str) -> String {
    text.to_lowercase()
}

/// Return `model_header_help`: the purpose, then the exact MODEL header entry to add.
pub(crate) fn model_header_help(purpose: &str, entry: &str) -> String {
    let indent = SETTING_SNIPPET_INDENT;
    format!(
        "{purpose}, add this to the MODEL header:\n{indent}MODEL (\n{indent}  {entry},\n\
         {indent}  ...\n{indent});"
    )
}

/// A parsed non-zero duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Duration {
    /// Years folded into months.
    pub(crate) total_months: u128,
    /// Days and smaller units as whole seconds.
    pub(crate) fixed_seconds: u128,
    /// Amounts by unit, in `UNITS` order.
    amounts: [u128; 6],
}

impl Duration {
    /// Return whether only days are non-zero, like `units == {"d"}`.
    pub(crate) fn is_whole_days(&self) -> bool {
        self.amounts
            .iter()
            .enumerate()
            .all(|(index, amount)| (index == DAY_UNIT_INDEX) == (*amount != 0))
    }

    /// Return the day amount.
    pub(crate) fn days(&self) -> u128 {
        self.amounts[DAY_UNIT_INDEX]
    }
}

/// `Duration.parse(text)`, `None` when it does not parse, or why the duration is rejected.
pub(crate) fn parse_duration(text: &str) -> Result<Option<Duration>, DurationNumberError> {
    let text: &str = text.strip_suffix('\n').unwrap_or(text);
    let is_digit = |character: char| is_decimal_digit(character);
    let mut amounts = [0_u128; 6];
    let mut next_unit = 0;
    let mut rest = text;
    let mut non_ascii = false;
    while !rest.is_empty() {
        let digits: usize = rest
            .char_indices()
            .find(|(_, character)| !is_digit(*character))
            .map_or(rest.len(), |(at, _)| at);
        if digits == 0 {
            return Ok(None);
        }
        let Some(unit) =
            (next_unit..UNITS.len()).find(|index| rest[digits..].starts_with(UNITS[*index]))
        else {
            return Ok(None);
        };
        non_ascii |= !rest[..digits].is_ascii();
        amounts[unit] = bounded_amount(&rest[..digits]);
        rest = &rest[digits + UNITS[unit].len()..];
        next_unit = unit + 1;
    }
    if non_ascii {
        return Err(DurationNumberError::NonAsciiDigits);
    }
    if amounts.contains(&u128::MAX) {
        return Err(DurationNumberError::TooLarge);
    }
    let total_months = amounts[0] * MONTHS_PER_YEAR + amounts[1];
    let fixed_seconds = amounts[DAY_UNIT_INDEX..]
        .iter()
        .zip(UNIT_SECONDS)
        .map(|(amount, seconds)| amount * seconds)
        .sum();
    if total_months == 0 && fixed_seconds == 0 {
        return Ok(None);
    }
    Ok(Some(Duration {
        total_months,
        fixed_seconds,
        amounts,
    }))
}

/// The amount `digits` spell, or `u128::MAX` when it is not ASCII or exceeds a signed 64-bit integer.
fn bounded_amount(digits: &str) -> u128 {
    match digits.parse::<u128>() {
        Ok(amount) if amount <= MAX_DURATION_AMOUNT => amount,
        Ok(_) | Err(_) => u128::MAX,
    }
}
