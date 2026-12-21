use crate::server_config::constants::BYTE_UNITS;
use crate::server_config::models::ByteCount;

/// The bytes a `key` setting names, if it is set.
pub fn bytes_setting(value: &Option<ByteCount>, key: &str) -> Result<Option<u64>, String> {
    Ok(match value {
        Some(ByteCount::Number(bytes)) => Some(*bytes),
        Some(ByteCount::Text(text)) => Some(byte_count(text, key)?),
        None => None,
    })
}

/// `20GB`, `500 MB` or `2GiB` as bytes; decimal units step by 1000 and binary ones by 1024.
fn byte_count(text: &str, key: &str) -> Result<u64, String> {
    let invalid =
        || format!("{key} must be a number of bytes or text such as \"20GB\", not {text:?}");
    let trimmed: &str = text.trim();
    let split: usize = trimmed
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let (digits, unit) = trimmed.split_at(split);
    let count: u64 = digits.parse().map_err(|_| invalid())?;
    let scale: u64 = BYTE_UNITS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(unit.trim()))
        .map(|(_, scale)| *scale)
        .ok_or_else(invalid)?;
    count.checked_mul(scale).ok_or_else(invalid)
}
