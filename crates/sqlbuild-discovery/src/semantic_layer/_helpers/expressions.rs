//! The names an expression over metrics reads: words outside quotes that call nothing and are no SQL word.

use crate::semantic_layer::constants::SQL_WORDS;

/// Whether `character` may continue a name.
fn continues_name(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '.'
}

/// The index after the quoted text that opens at `start`, which `quote` closes; a doubled quote stays inside.
fn after_quoted(characters: &[char], start: usize, quote: char) -> usize {
    let mut index: usize = start + 1;
    while index < characters.len() {
        if characters[index] == quote {
            if characters.get(index + 1) == Some(&quote) {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    index
}

/// Whether the first character after `index` that is not whitespace is `(`.
fn calls(characters: &[char], index: usize) -> bool {
    characters[index..]
        .iter()
        .find(|character| !character.is_whitespace())
        == Some(&'(')
}

/// Each name `expression` reads, in order: `revenue`, or `orders.revenue`; a type after `AS` is skipped.
pub(crate) fn read_names(expression: &str) -> Vec<String> {
    let characters: Vec<char> = expression.chars().collect();
    let mut names: Vec<String> = Vec::new();
    let mut after_as: bool = false;
    let mut index: usize = 0;
    while index < characters.len() {
        let character: char = characters[index];
        if character == '\'' || character == '"' {
            index = after_quoted(&characters, index, character);
            continue;
        }
        if character.is_ascii_digit() {
            while index < characters.len() && continues_name(characters[index]) {
                index += 1;
            }
            continue;
        }
        if !(character.is_ascii_alphabetic() || character == '_') {
            index += 1;
            continue;
        }
        let start: usize = index;
        while index < characters.len() && continues_name(characters[index]) {
            index += 1;
        }
        let word: String = characters[start..index].iter().collect();
        let lowered: String = word.to_ascii_lowercase();
        let skipped: bool =
            after_as || calls(&characters, index) || SQL_WORDS.contains(&lowered.as_str());
        after_as = lowered == "as";
        if !skipped {
            names.push(word);
        }
    }
    names
}
