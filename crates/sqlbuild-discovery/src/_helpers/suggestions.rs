//! Python's `unsupported_keys_help`: nearest supported key suggestions, as every project host words them.

pub(crate) fn unsupported_keys_help(keys: &[&str], supported_keys: &[String]) -> String {
    let supported: Vec<&str> = supported_keys.iter().map(String::as_str).collect();
    dagnet_project::rules::main::unsupported_keys_help::unsupported_keys_help(keys, &supported)
}
