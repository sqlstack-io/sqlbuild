//! The byte offset of each code point of a text.

/// The byte offset of each code point of `text`, then its length, so code point `n` starts at index `n` and the end is one past the last.
#[must_use]
pub fn char_byte_offsets(text: &str) -> Vec<usize> {
    let mut offsets: Vec<usize> = text.char_indices().map(|(offset, _)| offset).collect();
    offsets.push(text.len());
    offsets
}
