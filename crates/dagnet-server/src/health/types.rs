use crate::health::models::{ServerHealth, StoredLocationReport};
use dagnet_store::store::errors::ControlError;

/// The health loop can use only these reserved reads, never a control writer.
pub trait ControlProbe: Send + Sync {
    fn attach(&self, health: &ServerHealth);
    fn locations(
        &self,
    ) -> impl Future<Output = Result<Vec<StoredLocationReport>, ControlError>> + Send;
    fn diagnose(&self, health: &ServerHealth) -> impl Future<Output = ()> + Send;
}
