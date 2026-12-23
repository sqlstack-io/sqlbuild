use uuid::Uuid;
impl dagnet_server::acknowledgements::types::AcknowledgementHost
    for crate::authorization::models::Action
{
    fn run_changed(run_id: Uuid) -> dagnet_store::store::models::ChangeKey {
        dagnet_server::changes::models::Change::Run(run_id).into()
    }
    fn attention_changed(
        location_id: Uuid,
        target: &str,
    ) -> dagnet_store::store::models::ChangeKey {
        dagnet_server::changes::models::Change::Attention(location_id, target.into()).into()
    }
    type LocationState = crate::platform::models::LocationState;
    type RunFailure = crate::platform::models::RunFailureEvent;
}
