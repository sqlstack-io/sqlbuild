#[path = "tests/test_discover_model_files.rs"]
mod discover_model_files;
#[path = "tests/test_header_facts.rs"]
mod header_facts;
#[path = "tests/helpers.rs"]
mod helpers;
#[path = "tests/test_model_file_stem.rs"]
mod model_file_stem;
#[path = "tests/test_types.rs"]
mod test_types;
#[cfg(unix)]
#[path = "tests/test_undecodable_names.rs"]
mod undecodable_names;
#[cfg(windows)]
#[path = "tests/test_windows_undecodable_names.rs"]
mod windows_undecodable_names;
