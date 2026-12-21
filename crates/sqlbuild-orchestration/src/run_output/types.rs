//! Shapes run output reads share.

/// Reports one run change under its event key: `Ok` once the server acknowledged it, else why it didn't.
pub trait NodeLogReport: std::fmt::Debug + Send + Sync {
    /// Send `change` under `key` and wait for the server's acknowledgement, or say why it didn't come.
    fn report(&self, key: &str, change: &crate::runs::models::RunChange) -> Result<(), String>;
}
