use serde::de::DeserializeOwned;
/// Product records retain their full wire representation, including host-specific fields.
pub trait RunViews: Sized {
    fn render_runs(runs: &[Self::Run]) -> String;
    fn render_details(details: &DetailsFor<Self>) -> String;
    type Run: dagnet_server::runs::types::FamilyMember + serde::Serialize;
    type Node: DeserializeOwned + serde::Serialize;
    type Failure: DeserializeOwned + serde::Serialize;
    type Root: DeserializeOwned + serde::Serialize;
    fn queued_at(run: &Self::Run) -> chrono::DateTime<chrono::Utc>;
    fn job(run: &Self::Run) -> Option<&str>;
    fn failed_key(node: &Self::Node) -> Option<&str>;
}

pub type DetailsFor<V> = crate::person_login::models::RunDetails<
    <V as RunViews>::Run,
    <V as RunViews>::Node,
    <V as RunViews>::Root,
    <V as RunViews>::Failure,
>;
