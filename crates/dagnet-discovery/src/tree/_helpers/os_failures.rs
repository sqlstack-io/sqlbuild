//! Python's `OSError` fields for a refused read or listing, per platform.

use crate::tree::models::ReadFailure;

/// The high half of a `FACILITY_WIN32` HRESULT, which wraps a Win32 error in its low half.
const WIN32_HRESULT_HIGH: u32 = 0x8007_0000;
const HRESULT_HIGH_MASK: u32 = 0xFFFF_0000;
const HRESULT_CODE_MASK: i32 = 0xFFFF;

/// Python's `OSError` for a directory that cannot be listed on this platform.
pub(crate) fn listing_failure(error: &std::io::Error) -> ReadFailure {
    os_listing_failure(error.raw_os_error(), error.to_string(), cfg!(windows))
}

/// `open()` reports the C runtime's errno; on Windows the C runtime maps the Win32 error.
pub(crate) fn os_read_failure(code: Option<i32>, message: String, windows: bool) -> ReadFailure {
    ReadFailure::Io {
        errno: if windows {
            code.map(windows_errno)
        } else {
            code
        },
        winerror: None,
        message,
    }
}

/// Listing reports the POSIX errno, or on Windows the Win32 error and its system message.
pub(crate) fn os_listing_failure(code: Option<i32>, message: String, windows: bool) -> ReadFailure {
    if windows {
        ReadFailure::Io {
            errno: None,
            winerror: code,
            message: windows_message(&message),
        }
    } else {
        ReadFailure::Io {
            errno: code,
            winerror: None,
            message,
        }
    }
}

/// The system message without Rust's ` (os error N)` and the trailing dots CPython strips.
fn windows_message(message: &str) -> String {
    let text: &str = message
        .rfind(" (os error ")
        .map_or(message, |end| &message[..end]);
    text.trim_end_matches(|character: char| character == '.' || character <= ' ')
        .to_owned()
}

/// CPython's `winerror_to_errno` (`PC/errmap.h`), which mirrors the C runtime's mapping.
pub(crate) fn windows_errno(code: i32) -> i32 {
    let code: i32 = if code.cast_unsigned() & HRESULT_HIGH_MASK == WIN32_HRESULT_HIGH {
        code & HRESULT_CODE_MASK
    } else {
        code
    };
    match code {
        10004 | 10009 | 10013 | 10014 | 10022 | 10024 => code - 10000,
        10000..=11999 => code,
        2 | 3 | 15 | 18 | 53 | 67 | 161 | 206 => 2,
        10 => 7,
        11 | 188..=202 => 8,
        6 | 114 | 130 => 9,
        128 | 129 => 10,
        89 | 164 | 215 => 11,
        7 | 8 | 9 | 1816 => 12,
        5 | 16 | 19..=36 | 65 | 82 | 83 | 108 | 132 | 158 | 167 => 13,
        80 | 183 => 17,
        17 => 18,
        267 => 20,
        4 => 24,
        112 => 28,
        109 | 232 => 32,
        145 => 41,
        1113 => 42,
        _ => 22,
    }
}
