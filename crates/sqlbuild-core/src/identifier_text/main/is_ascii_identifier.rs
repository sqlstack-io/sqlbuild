//! Whether text is one plain ASCII identifier.

/// `re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", text)`: a letter or underscore, then letters, digits or underscores.
#[must_use]
pub fn is_ascii_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}
