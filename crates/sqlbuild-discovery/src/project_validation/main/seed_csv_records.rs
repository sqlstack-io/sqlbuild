//! A whole seed CSV's records, for a SQL unit test that reads the seed from its file.

use std::path::Path;

use crate::project_validation::_helpers::csv_header::csv_records;
use crate::project_validation::models::CsvSettings;

/// Why a seed's CSV could not be read whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeedCsvRecordsError {
    /// The file is missing or unreadable, with the operating system's reason.
    Unreadable(String),
    /// The file holds more bytes than the limit.
    TooLarge { bytes: u64, limit: u64 },
    /// The text is not CSV `csv.reader` accepts, with its message.
    Invalid(String),
}

/// Every non-blank record of the CSV at `path`, its header first, when it holds at most
/// `max_bytes` bytes; the size is checked before the file is read.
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
    csv_records(&contents, settings).map_err(|error| SeedCsvRecordsError::Invalid(error.to_string()))
}
