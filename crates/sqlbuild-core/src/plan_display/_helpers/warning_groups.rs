//! Plan warnings grouped by message template, so one message about many names reads once.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::plan_display::_helpers::plan_pages::text;
use crate::plan_display::constants::{ELIDED_NAME, QUOTE_CHARACTERS};

/// One template and its warnings in plan order.
pub(crate) struct WarningGroup<'document> {
    pub(crate) template: String,
    pub(crate) warnings: Vec<&'document Value>,
}

/// Warnings grouped by template, largest group first and groups of a size in the order they first appear.
pub(crate) fn warning_groups<'document>(
    warnings: &[&'document Value],
) -> Vec<WarningGroup<'document>> {
    let mut groups: Vec<WarningGroup<'document>> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for warning in warnings {
        let template = warning_template(warning);
        let at = *index.entry(template.clone()).or_insert_with(|| {
            groups.push(WarningGroup {
                template,
                warnings: Vec::new(),
            });
            groups.len() - 1
        });
        groups[at].warnings.push(warning);
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.warnings.len()));
    groups
}

/// A group as the summary lists it: its template, its summary, size, and the things it names when they repeat.
pub(crate) fn group_json(group: &WarningGroup<'_>) -> Value {
    json!({
        "template": group.template,
        "summary": summary(group),
        "count": group.warnings.len(),
        "subject": subject(group),
    })
}

/// The template with each elided word every warning in the group shares put back, such as a date they all name;
/// a word whose parts differ between warnings, such as `2026-03-01` and `2026-06-01`, stays one elision.
fn summary(group: &WarningGroup<'_>) -> String {
    let pieces: Vec<&str> = group.template.split(ELIDED_NAME).collect();
    let elided: Vec<Vec<String>> = group
        .warnings
        .iter()
        .map(|warning| elided_message(warning).1)
        .collect();
    let mut out = pieces[0].to_owned();
    let mut slot = 0;
    while slot + 1 < pieces.len() {
        // Elisions joined by text with no space between them, as `…-…-…` is, make one word.
        let mut end = slot + 1;
        while end + 1 < pieces.len() && !pieces[end].contains(char::is_whitespace) {
            end += 1;
        }
        let word = |values: &Vec<String>| -> Option<String> {
            let mut word = values.get(slot)?.clone();
            for (piece, value) in pieces[slot + 1..end].iter().zip(values.get(slot + 1..end)?) {
                word.push_str(piece);
                word.push_str(value);
            }
            Some(word)
        };
        let mut words = elided.iter().map(&word);
        match words.next().flatten() {
            Some(shared) if words.all(|other| other.as_deref() == Some(shared.as_str())) => {
                out.push_str(&shared);
            }
            _ => out.push_str(ELIDED_NAME),
        }
        out.push_str(pieces[end]);
        slot = end;
    }
    out
}

/// A template opening with a noun, such as `scenario …`, whose warnings name fewer of those than they number.
fn subject(group: &WarningGroup<'_>) -> Value {
    let noun = group
        .template
        .split_once(" …")
        .map(|(noun, _)| noun)
        .filter(|noun| !noun.is_empty() && noun.chars().all(is_word));
    let named: Option<HashSet<&str>> = group
        .warnings
        .iter()
        .map(|warning| named(warning))
        .collect();
    match (noun, named) {
        (Some(noun), Some(named))
            if group.warnings.len() > 1 && named.len() < group.warnings.len() =>
        {
            json!({"noun": noun.to_lowercase(), "count": named.len()})
        }
        _ => Value::Null,
    }
}

/// The message without its leading model name, with quoted names and generated-looking names elided.
fn warning_template(warning: &Value) -> String {
    let template = elided_message(warning).0;
    match template.strip_suffix('.') {
        Some(rest) if rest.ends_with(ELIDED_NAME) => rest.to_owned(),
        _ => template,
    }
}

/// The message without its leading model name and with names elided, and the text of each elision in order.
fn elided_message(warning: &Value) -> (String, Vec<String>) {
    let message = text(warning, "message");
    let model = text(warning, "model_name");
    let message = message
        .strip_prefix(model)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|_| !model.is_empty())
        .map_or(message, str::trim);
    let (message, quoted) = elide_quoted(message);
    elide_generated(&message, quoted)
}

/// Each `'…'`, `` `…` `` or `"…"` span as one elision, and each span with its quotes (a `…` already there is its
/// own); an unclosed quote stays.
fn elide_quoted(message: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(message.len());
    let mut spans = Vec::new();
    let mut rest = message;
    while let Some(character) = rest.chars().next() {
        let after = &rest[character.len_utf8()..];
        if QUOTE_CHARACTERS.contains(&character)
            && let Some(end) = after.find(character)
        {
            let span_end = character.len_utf8() + end + character.len_utf8();
            out.push_str(ELIDED_NAME);
            spans.push(rest[..span_end].to_owned());
            rest = &rest[span_end..];
        } else {
            if rest.starts_with(ELIDED_NAME) {
                spans.push(ELIDED_NAME.to_owned());
            }
            out.push(character);
            rest = after;
        }
    }
    (out, spans)
}

/// Each word with a digit or a double underscore, as generated names have, as one elision, and the text of every
/// elision in order: the quoted spans `elide_quoted` took out and the words taken out here.
fn elide_generated(message: &str, quoted: Vec<String>) -> (String, Vec<String>) {
    let mut out = String::with_capacity(message.len());
    let mut elided = Vec::new();
    let mut quoted = quoted.into_iter();
    let mut word = String::new();
    for character in message.chars().chain(std::iter::once(' ')) {
        if is_word(character) {
            word.push(character);
            continue;
        }
        if word.contains("__") || word.chars().any(|letter| letter.is_ascii_digit()) {
            out.push_str(ELIDED_NAME);
            elided.push(std::mem::take(&mut word));
        } else {
            out.push_str(&word);
        }
        word.clear();
        if ELIDED_NAME.starts_with(character) {
            elided.extend(quoted.next());
        }
        out.push(character);
    }
    out.pop();
    (out, elided)
}

/// The nonempty name a warning's message quotes first.
fn named(warning: &Value) -> Option<&str> {
    first_quoted(text(warning, "message")).filter(|name| !name.is_empty())
}

/// The text inside the message's first quoted span.
fn first_quoted(message: &str) -> Option<&str> {
    let (start, quote) = message.char_indices().find(|(at, character)| {
        QUOTE_CHARACTERS.contains(character)
            && message[at + character.len_utf8()..].contains(*character)
    })?;
    let inner = &message[start + quote.len_utf8()..];
    inner.split(quote).next()
}

const fn is_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}
