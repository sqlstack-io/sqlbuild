//! A whole seed CSV's records, for a SQL unit test that reads the seed from its file.

use std::path::Path;

use crate::project_validation::_helpers::csv_header::csv_records;
use crate::project_validation::errors::SeedCsvRecordsError;
use crate::project_validation::models::CsvSettings;

/// The CSV's non-blank records, header first, if it holds at most `max_bytes` (checked unread).
pub fn seed_csv_records(
    path: &Path,
    settings: &CsvSettings,
    max_bytes: u64,
) -> Result<Vec<Vec<String>>, SeedCsvRecordsError> {
    let bytes: u64 = std::fs::metadata(path)
        .map_err(|error| SeedCsvRecordsError::Unreadable(error.to_string()))?
        .len();
    if bytes > max_bytes {
        return Err(SeedCsvRecordsError::TooLarge {
            bytes,
            limit: max_bytes,
        });
    }
    let contents: Vec<u8> =
        std::fs::read(path).map_err(|error| SeedCsvRecordsError::Unreadable(error.to_string()))?;
    csv_records(&contents, settings)
        .map_err(|error| SeedCsvRecordsError::Invalid(error.to_string()))
}
